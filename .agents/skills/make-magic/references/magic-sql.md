# Magic SQL

Use this when a new magic also needs database registration.

Store each magic in its own versioned Flyway migration in the database
repository (`/home/yunseong/dev/arcane-casters/database/migration/`), for
example `V050_20261020__register_magic_name.sql`. This repository holds no
production SQL.

## Rules

- `magics.name` must equal the bean name registered in the Rust family
  `register` function.
- Prefer idempotent SQL so the migration can be re-run safely.
- Use the next unused Flyway version, numbered against the top of the database
  stack (database pull requests always stack). Never edit an applied migration.
- Publish the database migration before game-server code that requires it.
- Read the newest `register_*` migration first and copy its shape. The current
  models, in order of reference value:
  `migration/V045_20261017__register_arcane_infantry_and_crater_carrier.sql` (two
  Spawn magics with parameters, `prefab_elements` and tags) and
  `migration/V040_20261012__register_bean_shooter.sql`.

## Current model (`magics` carries the cast)

A magic is one `magics` row. There is no recipe in this model. Columns:

- `access_type`: `'DEFAULT'` for a magic every player has; copy another magic's
  value to match its unlock rules (V040 reads it from `aqua_archer`).
- `element`: one of `Fire Water Lightning Rock Nature Wind None`. This is only
  the magic's primary element; the elements the spawned object carries come
  from `prefab_elements`.
- `cast_kind`: `Shot Drop Explosion Summon Spawn Code`, matching the Rust family
  (`shoot`, `drop`, `explode`, `build`, `spawn`). `Code` needs no `prefab`; every
  other kind needs `prefab`.
- `prefab`: the prefab name, usually equal to `magics.name`.
- `indicator`: jsonb aim indicator, `{"version": 1, "layers": [...]}`. Radius
  values may point at a parameter: `{"object": "<game_objects.name>", "parameter": "radius"}`.

```sql
-- the game object the magic reads mana_cost and range under
WITH required_objects(name) AS (VALUES ('magic_name'))
INSERT INTO game_objects(name)
SELECT name FROM required_objects ro
WHERE NOT EXISTS (SELECT 1 FROM game_objects go WHERE go.name = ro.name);

INSERT INTO magics(name, access_type, element, cast_kind, prefab, indicator)
SELECT 'magic_name', 'DEFAULT', 'Nature', 'Spawn', 'magic_name',
       jsonb_build_object('version', 1, 'layers', jsonb_build_array(
           jsonb_build_object('shape', 'circle', 'origin', 'target',
               'radius', jsonb_build_object('object', 'magic_name', 'parameter', 'radius'))))
WHERE NOT EXISTS (SELECT 1 FROM magics m WHERE m.name = 'magic_name');
```

After the `magics` row, the same migration usually also:

- adds the `parameters` and `parameter_values` rows (`mana_cost`, `range`,
  `magic_id`, and the unit's stats): see the `make-parameter` skill and its
  `references/prefab-parameter-sql.md`. `magic_id` is the `magics.id` stored as a
  value on the game object (V045 does it with a `JOIN magics m`).
- adds `prefab_elements(prefab, element)` rows for every element the object
  carries (a two-element object has two rows).
- adds the prefab tags and calls `SELECT sync_magic_tags_from_game_objects();`
  (see `make-prefab`, `references/prefab-tags.md`).
- ends with a `DO $$ ... RAISE EXCEPTION` check that the rows exist.

## Recipe model (Java original)

When a branch still resolves a magic from cards, a magic is also a recipe in
`magic_cards`. Only modify `magics` and `magic_cards`, assume the needed rows
already exist in `cards`, and spell `cards.name` as stored, with a leading
capital (`Nature`, `Wind`, `Drop`). `leafair` is a `Nature + Drop` recipe:

```sql
WITH inserted_magic AS (
    INSERT INTO magics(name)
    SELECT 'leafair'
    WHERE NOT EXISTS (
        SELECT 1
        FROM magics
        WHERE name = 'leafair'
    )
    RETURNING id
),
target_magic AS (
    SELECT id FROM inserted_magic
    UNION ALL
    SELECT id
    FROM magics
    WHERE name = 'leafair'
),
target_cards AS (
    SELECT id
    FROM cards
    WHERE name IN ('Nature', 'Drop')
)
INSERT INTO magic_cards(magic_id, card_id)
SELECT tm.id, tc.id
FROM target_magic tm
CROSS JOIN target_cards tc
WHERE NOT EXISTS (
    SELECT 1
    FROM magic_cards mc
    WHERE mc.magic_id = tm.id
      AND mc.card_id = tc.id
);
```

Generic template: replace `magic_name` and the card list.

```sql
WITH inserted_magic AS (
    INSERT INTO magics(name)
    SELECT 'magic_name'
    WHERE NOT EXISTS (
        SELECT 1
        FROM magics
        WHERE name = 'magic_name'
    )
    RETURNING id
),
target_magic AS (
    SELECT id FROM inserted_magic
    UNION ALL
    SELECT id
    FROM magics
    WHERE name = 'magic_name'
),
target_cards AS (
    SELECT id
    FROM cards
    WHERE name IN ('CardA', 'CardB', 'CardC')
)
INSERT INTO magic_cards(magic_id, card_id)
SELECT tm.id, tc.id
FROM target_magic tm
CROSS JOIN target_cards tc
WHERE NOT EXISTS (
    SELECT 1
    FROM magic_cards mc
    WHERE mc.magic_id = tm.id
      AND mc.card_id = tc.id
);
```

The recipe template inserts a `magics` row with only a name, which the current
`magics` table rejects (`cast_kind` is NOT NULL); use it only against a
database that still has that shape.
