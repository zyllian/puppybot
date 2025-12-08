CREATE TABLE IF NOT EXISTS user_roles (
	user_id TEXT NOT NULL,
	guild_id TEXT NOT NULL,
	role_id TEXT NOT NULL,
	UNIQUE(user_id, guild_id) ON CONFLICT REPLACE
);
