-- Choices for the whole site, made on the admin page. Always one row.
CREATE TABLE site_settings (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    signups_open boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO site_settings DEFAULT VALUES;

-- The admin is now set by ADMIN_EMAIL, so roles no longer give access.
UPDATE users SET role = 'user' WHERE role = 'admin';
