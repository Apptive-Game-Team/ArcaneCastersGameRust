ALTER TABLE users ADD COLUMN mmr smallint NOT NULL DEFAULT 1000;
ALTER TABLE users ADD COLUMN total_wins integer NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN status text NOT NULL DEFAULT 'OnPlaying';
CREATE TYPE game_type AS ENUM ('PVP','Practice','PVE');
CREATE TABLE statistic_games (
    id bigserial PRIMARY KEY, outcome text, win_user_id bigint, loss_user_id bigint,
    duration bigint, game_type game_type, server_version text CHECK(server_version <> 'reject'), event_schema_version integer
);
CREATE TABLE statistic_game_decks(user_id bigint, statistic_game_id bigint, magic_id bigint, count integer);
CREATE TABLE statistic_game_magics(user_id bigint, statistic_game_id bigint, magic_id bigint, count integer);
CREATE TABLE statistic_update_time(statistic_game_id bigint, name text, min_interval_ns bigint, max_interval_ns bigint, mean_interval_ns real);
CREATE TABLE user_scenarios(user_id bigint, scenario_id bigint, state text);
INSERT INTO user_scenarios VALUES(11,2,'OPEN');
INSERT INTO users(id,novice_progress) VALUES(-3,1);
