ALTER TABLE wishlist ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;

UPDATE wishlist SET sort_order = rowid WHERE sort_order = 0;
