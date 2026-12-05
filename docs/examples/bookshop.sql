CREATE TABLE authors (
  author_id integer PRIMARY KEY,
  name text NOT NULL,
  country text
);
CREATE TABLE books (
  book_id integer PRIMARY KEY,
  author_id integer REFERENCES authors (author_id),
  title text NOT NULL,
  published date,
  price numeric(8, 2)
);
CREATE TABLE customers (
  customer_id integer PRIMARY KEY,
  email text UNIQUE,
  name text
);
CREATE TABLE orders (
  order_id integer PRIMARY KEY,
  customer_id integer REFERENCES customers (customer_id),
  ordered_at timestamp
);
CREATE TABLE order_lines (
  order_id integer REFERENCES orders (order_id),
  book_id integer REFERENCES books (book_id),
  quantity integer,
  PRIMARY KEY (order_id, book_id)
);
