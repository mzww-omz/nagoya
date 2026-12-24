-- v0.9.0: optional user-selected ISO 3166-1 alpha-2 country code.
-- Country is user-controlled and optional; never inferred from IP.
-- Existing accounts keep NULL (no country information).

ALTER TABLE users ADD COLUMN country_code TEXT;

-- Validate the format at the database level: exactly 2 uppercase letters
-- when set. The application layer validates against the full ISO 3166-1
-- alpha-2 list; this constraint is a defense-in-depth format check.
ALTER TABLE users ADD CONSTRAINT users_country_code_format
    CHECK (country_code IS NULL OR (country_code ~ '^[A-Z]{2}$'));

-- Index for country-filtered ranking queries.
CREATE INDEX users_country_code_idx ON users (country_code) WHERE country_code IS NOT NULL;
