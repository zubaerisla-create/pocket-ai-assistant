use std::collections::BTreeMap;

use crate::{error::ApiError, modules::auth::password};

/// Collects every problem, so a form can show them all at once.
#[derive(Default)]
pub struct Validator {
    fields: BTreeMap<String, String>,
}

impl Validator {
    pub fn require(&mut self, field: &str, ok: bool, message: &str) {
        if !ok {
            self.fields
                .entry(field.to_owned())
                .or_insert_with(|| message.to_owned());
        }
    }

    pub fn text(&mut self, field: &str, value: &str, min: usize, max: usize) -> String {
        let value = value.trim();
        let length = value.chars().count();
        self.require(
            field,
            (min..=max).contains(&length) && !value.chars().any(char::is_control),
            &format!("Use {min} to {max} characters."),
        );
        value.to_owned()
    }

    pub fn email(&mut self, field: &str, value: &str) -> String {
        let value = value.trim();
        let ok = value.len() <= 254
            && value.parse::<lettre::Address>().is_ok()
            && value.rsplit('@').next().is_some_and(|d| d.contains('.'));
        self.require(field, ok, "Enter a valid email address.");
        value.to_owned()
    }

    pub fn password(&mut self, field: &str, value: &str, email: &str) {
        let length = value.chars().count();
        self.require(
            field,
            (password::MIN_LENGTH..=password::MAX_LENGTH).contains(&length),
            &format!(
                "Use {} to {} characters.",
                password::MIN_LENGTH,
                password::MAX_LENGTH
            ),
        );
        let first = value.chars().next();
        self.require(
            field,
            !value.eq_ignore_ascii_case(email) && value.chars().any(|c| Some(c) != first),
            "This password is too easy to guess.",
        );
    }

    pub fn finish(self) -> Result<(), ApiError> {
        if self.fields.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Invalid(self.fields))
        }
    }
}
