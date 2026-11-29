CREATE TABLE IF NOT EXISTS wishlist_price_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    allowed_shop_ids TEXT NOT NULL DEFAULT '[]'
);

INSERT OR IGNORE INTO wishlist_price_settings (id) VALUES (1);
