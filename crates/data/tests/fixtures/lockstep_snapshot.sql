CREATE TABLE game_objects(id bigint PRIMARY KEY, name text NOT NULL);
        CREATE TABLE parameters(id bigint PRIMARY KEY, name text NOT NULL);
        CREATE TABLE parameter_values(game_object_id bigint, parameter_id bigint, value float8);
        CREATE TABLE magics(id bigint PRIMARY KEY, name text NOT NULL, element text);
        CREATE TABLE user_magics(user_id bigint, magic_id bigint);
        CREATE TABLE users(id bigint PRIMARY KEY, selected_deck_id bigint, novice_progress real);
        CREATE TABLE decks(id bigint PRIMARY KEY);
        CREATE TABLE deck_cards(deck_id bigint, magic_id bigint, count integer);
        CREATE TABLE bot_personas(user_id bigint PRIMARY KEY, name text, tier text, thinking_time_ms integer,
            reaction_interval_frames integer, counter_aggression float8, enabled boolean, hospitality boolean,
            temperament text, brain_type text, llm_model text);
        CREATE TABLE tags(id bigint PRIMARY KEY, name text NOT NULL);
        CREATE TABLE magic_tags(magic_id bigint, tag_id bigint);
        CREATE TABLE game_object_tags(game_object_id bigint, tag_id bigint);
        CREATE TABLE tag_counter_rules(attacker_tag_id bigint, target_tag_id bigint, weight float8);
        CREATE TABLE stages(id bigint PRIMARY KEY, map_type text);
        CREATE TABLE scenarios(id bigint PRIMARY KEY, stage_id bigint);
        CREATE TABLE pve_scenario_installers(scenario_id bigint, sort_order integer, installer_id text,
            prefab_type text, master text, position_x integer, position_y integer, position_z integer, max_hp integer);
        CREATE TABLE pve_scenario_objectives(scenario_id bigint, sort_order integer, installer_id text);
        CREATE TABLE pve_scenario_rules(scenario_id bigint, win_condition text, survive_seconds integer);
        CREATE TABLE pve_scenario_events(id bigint, scenario_id bigint, sort_order integer, event_id text,
            trigger_type text, trigger_value integer, target_installer_id text, speaker_installer_id text, message_key text);
        CREATE TABLE pve_scenario_event_lines(event_row_id bigint, line_order integer, line_text text);
        CREATE TABLE pve_scenario_event_actions(event_row_id bigint, action_order integer, action_type text,
            installer_id text, prefab_type text, count integer, interval_seconds real,
            position_x integer, position_z integer, max_hp integer, bgm_key text);
        CREATE TABLE pve_scenario_shields(scenario_id bigint, installer_id text, source_installer_id text);
        INSERT INTO stages VALUES(1,'Forest');
        INSERT INTO scenarios VALUES(1,1),(2,NULL);
        INSERT INTO pve_scenario_installers VALUES(1,2,'b','Tower','Right',10,0,5,200),
            (1,1,'a','Tower','Right',12,0,5,100);
        INSERT INTO pve_scenario_objectives VALUES(1,2,'b'),(1,1,'a');
        INSERT INTO pve_scenario_rules VALUES(2,'Survive',45);
        INSERT INTO pve_scenario_events VALUES(10,1,1,'start','Time',0,NULL,'a','intro');
        INSERT INTO pve_scenario_event_lines VALUES(10,2,'second'),(10,1,'first');
        INSERT INTO pve_scenario_event_actions VALUES(10,2,'PlayBgm',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL),
            (10,1,'SetSpawner','a','Tower',2,1.25,NULL,NULL,NULL,NULL);
        INSERT INTO pve_scenario_shields VALUES(1,'b','a');
        INSERT INTO game_objects VALUES(1,'Player');
        INSERT INTO parameters VALUES(1,'hp'),(2,'speed'),(3,'optional');
        INSERT INTO parameter_values VALUES(1,1,100),(1,2,1.25),(1,3,NULL);
        INSERT INTO magics VALUES(8,'water_shot','WATER'),(7,'fire_shot','FIRE');
        INSERT INTO user_magics VALUES(11,8),(11,7),(22,8),(33,7);
        INSERT INTO users VALUES(11,1,0.15),(22,2,0.5),(-2,3,0.1);
        INSERT INTO decks VALUES(1),(2),(3);
        INSERT INTO deck_cards VALUES(1,8,1),(1,7,2),(2,8,2),(3,7,15);
        INSERT INTO bot_personas VALUES(-2,'Test Bot','ELITE',125,4,-0.25,true,false,'SMUG','OPENROUTER',' model ');
        INSERT INTO tags VALUES(1,'attack'),(2,'unit'),(3,'air');
        INSERT INTO magic_tags VALUES(7,3),(7,1),(7,1);
        INSERT INTO game_object_tags VALUES(1,2);
        INSERT INTO tag_counter_rules VALUES(1,2,0.75),(1,2,-0.25),(3,2,-1.25);
