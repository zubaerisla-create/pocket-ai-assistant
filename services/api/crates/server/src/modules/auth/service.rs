use sqlx::PgPool;
use uuid::Uuid;

use super::{
    limiter::{Limiter, Rule},
    password::Passwords,
    repo::{self, Purpose, SessionInfo, SessionUser},
    token::{self, Token},
};
use crate::{error::ApiError, mail::Mailer};

const VERIFY_MINUTES: i32 = 24 * 60;
const RESET_MINUTES: i32 = 30;

pub struct NewUser {
    pub email: String,
    pub password: String,
    pub display_name: String,
    pub country: String,
}

#[derive(Clone)]
pub struct AuthService {
    pool: PgPool,
    passwords: Passwords,
    limiter: Limiter,
    mailer: Mailer,
}

impl AuthService {
    pub fn new(pool: PgPool, mailer: Mailer) -> Result<Self, ApiError> {
        Ok(Self {
            pool,
            passwords: Passwords::new()?,
            limiter: Limiter::default(),
            mailer,
        })
    }

    /// The reply is the same whether or not the email is taken.
    pub async fn register(&self, new: NewUser, ip: &str) -> Result<(), ApiError> {
        self.limiter.check(Rule::REGISTER_IP, ip)?;
        let hash = self.passwords.hash(new.password).await?;
        let mut tx = self.pool.begin().await?;
        let created =
            repo::insert_user(&mut tx, &new.email, &hash, &new.display_name, &new.country).await?;
        match created {
            Some(id) => {
                let link = self.new_link(&mut tx, id, Purpose::VerifyEmail).await?;
                tx.commit().await?;
                self.mailer.verify_email(&new.email, link.as_str());
            }
            None => self.mailer.already_registered(&new.email),
        }
        Ok(())
    }

    pub async fn login(
        &self,
        email: &str,
        password: String,
        ip: &str,
        user_agent: Option<&str>,
    ) -> Result<Token, ApiError> {
        self.limiter.check(Rule::LOGIN_IP, ip)?;
        self.limiter.check(Rule::LOGIN_ACCOUNT, email)?;
        let user = repo::by_email(&self.pool, email).await?;
        let stored = user.as_ref().map(|user| user.password_hash.clone());
        let matches = self.passwords.verify(password, stored).await?;
        let (true, Some(user)) = (matches, user) else {
            return Err(ApiError::BadCredentials);
        };
        let session = Token::generate()?;
        let mut db = self.pool.acquire().await?;
        repo::insert_session(&mut db, user.id, &token::hash(session.as_str()), user_agent).await?;
        Ok(session)
    }

    pub async fn session(&self, raw: &str) -> Result<Option<SessionUser>, ApiError> {
        Ok(repo::find_session(&self.pool, &token::hash(raw)).await?)
    }

    pub async fn verify_email(&self, raw: &str) -> Result<(), ApiError> {
        let mut tx = self.pool.begin().await?;
        let id = repo::use_one_time(&mut tx, Purpose::VerifyEmail, &token::hash(raw))
            .await?
            .ok_or(ApiError::BadLink)?;
        repo::mark_verified(&mut tx, id).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn resend_verification(&self, user_id: Uuid) -> Result<(), ApiError> {
        self.limiter
            .check(Rule::EMAIL_LINK, &format!("verify:{user_id}"))?;
        if let Some(user) = repo::by_id(&self.pool, user_id).await?
            && !user.verified
        {
            let mut tx = self.pool.begin().await?;
            let link = self
                .new_link(&mut tx, user.id, Purpose::VerifyEmail)
                .await?;
            tx.commit().await?;
            self.mailer.verify_email(&user.email, link.as_str());
        }
        Ok(())
    }

    /// The work runs in the background, so timing does not show whether an
    /// account exists.
    pub fn forgot_password(&self, email: String, ip: &str) -> Result<(), ApiError> {
        self.limiter.check(Rule::EMAIL_LINK_IP, ip)?;
        self.limiter
            .check(Rule::EMAIL_LINK, &format!("reset:{email}"))?;
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(error) = service.send_reset(&email).await {
                tracing::error!(?error, "password reset could not be prepared");
            }
        });
        Ok(())
    }

    async fn send_reset(&self, email: &str) -> Result<(), ApiError> {
        let Some(user) = repo::by_email(&self.pool, email).await? else {
            return Ok(());
        };
        let mut tx = self.pool.begin().await?;
        let link = self
            .new_link(&mut tx, user.id, Purpose::ResetPassword)
            .await?;
        tx.commit().await?;
        self.mailer.reset_password(&user.email, link.as_str());
        Ok(())
    }

    /// Ends every login. The link proves the email, so it also verifies it.
    pub async fn reset_password(
        &self,
        raw: &str,
        password: String,
        ip: &str,
    ) -> Result<(), ApiError> {
        self.limiter.check(Rule::EMAIL_LINK_IP, ip)?;
        let hash = self.passwords.hash(password).await?;
        let mut tx = self.pool.begin().await?;
        let id = repo::use_one_time(&mut tx, Purpose::ResetPassword, &token::hash(raw))
            .await?
            .ok_or(ApiError::BadLink)?;
        repo::set_password(&mut tx, id, &hash).await?;
        repo::mark_verified(&mut tx, id).await?;
        repo::revoke_all(&mut tx, id, None).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Ends every login and starts a new one for this browser.
    pub async fn change_password(
        &self,
        user_id: Uuid,
        current: String,
        new: String,
        user_agent: Option<&str>,
    ) -> Result<Token, ApiError> {
        self.confirm_password(user_id, current).await?;
        let hash = self.passwords.hash(new).await?;
        let session = Token::generate()?;
        let mut tx = self.pool.begin().await?;
        repo::set_password(&mut tx, user_id, &hash).await?;
        repo::revoke_all(&mut tx, user_id, None).await?;
        repo::insert_session(&mut tx, user_id, &token::hash(session.as_str()), user_agent).await?;
        tx.commit().await?;
        Ok(session)
    }

    pub async fn confirm_password(&self, user_id: Uuid, password: String) -> Result<(), ApiError> {
        self.limiter
            .check(Rule::PASSWORD_CHECK, &user_id.to_string())?;
        let user = repo::by_id(&self.pool, user_id).await?;
        let stored = user.map(|user| user.password_hash);
        if self.passwords.verify(password, stored).await? {
            Ok(())
        } else {
            Err(ApiError::BadCredentials)
        }
    }

    pub async fn sessions(
        &self,
        user_id: Uuid,
        current: Uuid,
    ) -> Result<Vec<SessionInfo>, ApiError> {
        Ok(repo::list_sessions(&self.pool, user_id, current).await?)
    }

    pub async fn end_session(&self, user_id: Uuid, id: Uuid) -> Result<(), ApiError> {
        if repo::revoke_session(&self.pool, user_id, id).await? {
            Ok(())
        } else {
            Err(ApiError::NotFound)
        }
    }

    pub async fn end_all_sessions(&self, user_id: Uuid) -> Result<(), ApiError> {
        let mut db = self.pool.acquire().await?;
        Ok(repo::revoke_all(&mut db, user_id, None).await?)
    }

    async fn new_link(
        &self,
        db: &mut sqlx::PgConnection,
        user_id: Uuid,
        purpose: Purpose,
    ) -> Result<Token, ApiError> {
        let minutes = match purpose {
            Purpose::VerifyEmail => VERIFY_MINUTES,
            Purpose::ResetPassword => RESET_MINUTES,
        };
        let link = Token::generate()?;
        repo::insert_one_time(db, user_id, purpose, &token::hash(link.as_str()), minutes).await?;
        Ok(link)
    }
}
