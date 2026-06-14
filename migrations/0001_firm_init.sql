CREATE TABLE IF NOT EXISTS ideas (
    id BIGSERIAL PRIMARY KEY,
    content TEXT NOT NULL,
    like_count INTEGER NOT NULL DEFAULT 0 CHECK (like_count >= 0),
    status TEXT NOT NULL DEFAULT 'published',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_ideas_status_like_created
    ON ideas (status, like_count DESC, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS idx_ideas_status_created
    ON ideas (status, created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS likes (
    id BIGSERIAL PRIMARY KEY,
    idea_id BIGINT NOT NULL REFERENCES ideas(id) ON DELETE CASCADE,
    anon_hash TEXT NOT NULL,
    ip_hash TEXT NOT NULL,
    ua_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT likes_idea_anon_unique UNIQUE (idea_id, anon_hash)
);

CREATE INDEX IF NOT EXISTS idx_likes_idea_id ON likes (idea_id);

CREATE TABLE IF NOT EXISTS moderation_logs (
    id BIGSERIAL PRIMARY KEY,
    content_hash TEXT NOT NULL,
    decision TEXT NOT NULL,
    labels JSONB NOT NULL DEFAULT '[]'::jsonb,
    provider_request_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_moderation_logs_created
    ON moderation_logs (created_at DESC);

CREATE TABLE IF NOT EXISTS rate_events (
    id BIGSERIAL PRIMARY KEY,
    action TEXT NOT NULL,
    anon_hash TEXT NOT NULL,
    ip_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_rate_events_action_anon_created
    ON rate_events (action, anon_hash, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_rate_events_action_ip_created
    ON rate_events (action, ip_hash, created_at DESC);

