-- 図書館の DB（uso800 formalize import の見本。docs/spec/formalize.md の 4 章）
--   uso800 formalize import examples/formalize/library.sql
CREATE TABLE members (
  id      INT PRIMARY KEY,
  name    TEXT NOT NULL
);

CREATE TABLE books (
  id        INT PRIMARY KEY,
  title     TEXT NOT NULL,
  holder_id INT REFERENCES members(id),
  state     VARCHAR(8) NOT NULL CHECK (state IN ('shelf', 'lent', 'lost'))
);

CREATE TABLE reservations (
  member_id INT REFERENCES members(id),
  book_id   INT REFERENCES books(id),
  PRIMARY KEY (member_id, book_id)
);
