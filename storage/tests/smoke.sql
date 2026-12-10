\set ON_ERROR_STOP on
BEGIN;
SET LOCAL search_path TO titan, public;
INSERT INTO streams (stream_id, venue, format_version) VALUES ('00000000-0000-0000-0000-000000000001', 'SIM', 1);
INSERT INTO instruments VALUES ('00000000-0000-0000-0000-000000000001', 1, 'TEST', 'USD', 1, 1);
INSERT INTO participants VALUES ('00000000-0000-0000-0000-000000000001', 1), ('00000000-0000-0000-0000-000000000001', 18446744073709551615);
INSERT INTO command_log VALUES ('00000000-0000-0000-0000-000000000001', 1, 'submit', '{}'), ('00000000-0000-0000-0000-000000000001', 2, 'submit', '{}');
INSERT INTO orders VALUES
 ('00000000-0000-0000-0000-000000000001', 1, 1, 1, 'sell', 100, 10, 5, 'partially_filled', 2),
 ('00000000-0000-0000-0000-000000000001', 2, 1, 18446744073709551615, 'buy', 101, 5, 0, 'filled', 2);
INSERT INTO trades VALUES ('00000000-0000-0000-0000-000000000001', 2, 1, 1, 1, 100, 5, 2);
INSERT INTO event_log (stream_id, command_sequence, event_index, event_type, payload)
 VALUES ('00000000-0000-0000-0000-000000000001', 2, 0, 'trade', '{}');
INSERT INTO projection_checkpoints VALUES ('00000000-0000-0000-0000-000000000001', 'orders', 2);
DO $$
BEGIN
    IF (SELECT count(*) FROM trades) <> 1 THEN RAISE EXCEPTION 'expected one trade'; END IF;
    BEGIN
        UPDATE orders SET remaining_quantity = 11 WHERE order_id = 1;
        RAISE EXCEPTION 'invalid quantity was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO event_log (stream_id, command_sequence, event_index, event_type, payload)
        VALUES ('00000000-0000-0000-0000-000000000001', 2, 0, 'duplicate', '{}');
        RAISE EXCEPTION 'duplicate event was accepted';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
END $$;
ROLLBACK;
