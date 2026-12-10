BEGIN;
CREATE SCHEMA titan;
SET LOCAL search_path TO titan, public;

-- Match the full range of unsigned Rust identifiers/quantities.
CREATE DOMAIN uint64 AS numeric(20,0)
    CHECK (VALUE BETWEEN 0 AND 18446744073709551615);
CREATE DOMAIN positive_uint64 AS uint64 CHECK (VALUE > 0);
CREATE DOMAIN instrument_id AS bigint CHECK (VALUE BETWEEN 0 AND 4294967295);
CREATE TYPE order_side AS ENUM ('buy', 'sell');
CREATE TYPE order_status AS ENUM ('open', 'partially_filled', 'filled', 'cancelled');

CREATE TABLE streams (
    stream_id uuid PRIMARY KEY,
    venue text NOT NULL,
    format_version integer NOT NULL CHECK (format_version > 0),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE instruments (
    stream_id uuid NOT NULL REFERENCES streams,
    instrument_id instrument_id NOT NULL,
    symbol text NOT NULL,
    currency char(3) NOT NULL,
    tick_size_minor positive_uint64 NOT NULL,
    lot_size positive_uint64 NOT NULL,
    PRIMARY KEY (stream_id, instrument_id),
    UNIQUE (stream_id, symbol)
);

CREATE TABLE participants (
    stream_id uuid NOT NULL REFERENCES streams,
    participant_id uint64 NOT NULL,
    PRIMARY KEY (stream_id, participant_id)
);

-- A projection of committed commands. Never use as matching authority.
CREATE TABLE command_log (
    stream_id uuid NOT NULL REFERENCES streams,
    command_sequence positive_uint64 NOT NULL,
    command_type text NOT NULL,
    payload jsonb NOT NULL,
    PRIMARY KEY (stream_id, command_sequence)
);

CREATE TABLE event_log (
    stream_id uuid NOT NULL,
    command_sequence positive_uint64 NOT NULL,
    event_index integer NOT NULL CHECK (event_index >= 0),
    event_type text NOT NULL,
    payload jsonb NOT NULL,
    projected_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (stream_id, command_sequence, event_index),
    FOREIGN KEY (stream_id, command_sequence) REFERENCES command_log
);

CREATE TABLE orders (
    stream_id uuid NOT NULL,
    order_id positive_uint64 NOT NULL,
    instrument_id instrument_id NOT NULL,
    participant_id uint64 NOT NULL,
    side order_side NOT NULL,
    price_ticks positive_uint64 NOT NULL,
    original_quantity positive_uint64 NOT NULL,
    remaining_quantity uint64 NOT NULL,
    status order_status NOT NULL,
    last_command_sequence positive_uint64 NOT NULL,
    PRIMARY KEY (stream_id, order_id),
    FOREIGN KEY (stream_id, instrument_id) REFERENCES instruments,
    FOREIGN KEY (stream_id, participant_id) REFERENCES participants,
    FOREIGN KEY (stream_id, last_command_sequence) REFERENCES command_log,
    CHECK (remaining_quantity <= original_quantity),
    CHECK ((status IN ('filled', 'cancelled') AND remaining_quantity = 0)
        OR (status = 'open' AND remaining_quantity = original_quantity)
        OR (status = 'partially_filled' AND remaining_quantity > 0 AND remaining_quantity < original_quantity))
);
CREATE INDEX orders_book_lookup ON orders (stream_id, instrument_id, side, price_ticks, order_id)
    WHERE status IN ('open', 'partially_filled');
CREATE INDEX orders_participant_lookup ON orders (stream_id, participant_id, order_id);

CREATE TABLE trades (
    stream_id uuid NOT NULL,
    taker_order_id positive_uint64 NOT NULL,
    fill_index positive_uint64 NOT NULL,
    maker_order_id positive_uint64 NOT NULL,
    instrument_id instrument_id NOT NULL,
    price_ticks positive_uint64 NOT NULL,
    quantity positive_uint64 NOT NULL,
    command_sequence positive_uint64 NOT NULL,
    PRIMARY KEY (stream_id, taker_order_id, fill_index),
    FOREIGN KEY (stream_id, taker_order_id) REFERENCES orders,
    FOREIGN KEY (stream_id, maker_order_id) REFERENCES orders,
    FOREIGN KEY (stream_id, instrument_id) REFERENCES instruments,
    FOREIGN KEY (stream_id, command_sequence) REFERENCES command_log,
    CHECK (maker_order_id <> taker_order_id)
);
CREATE INDEX trades_instrument_lookup ON trades (stream_id, instrument_id, command_sequence, fill_index);

CREATE TABLE projection_checkpoints (
    stream_id uuid NOT NULL REFERENCES streams,
    consumer text NOT NULL,
    last_command_sequence uint64 NOT NULL DEFAULT 0,
    PRIMARY KEY (stream_id, consumer)
);
COMMIT;
