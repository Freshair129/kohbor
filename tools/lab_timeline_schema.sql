-- Lab match database (LAB-004), schema_version 1. Used by tools/lab_timeline.py.
-- Derived data: rebuilt from the recorder folders, the app log, UI evidence sets and replay
-- bundles. Nothing a person types may live only here. Needs SQLite >= 3.38 (STRICT, ->>).
-- A `$.` path in a view is a GSI path listed in docs/data/; keys of other JSON columns are
-- written without `$.`.
PRAGMA foreign_keys = ON;

CREATE TABLE schema_info (
  schema_version INTEGER PRIMARY KEY,
  built_utc_ms   INTEGER NOT NULL,
  tool_version   TEXT NOT NULL
) STRICT;

CREATE TABLE ingest_file (
  file_id         INTEGER PRIMARY KEY,
  kind            TEXT NOT NULL CHECK (kind IN ('header','gsi','footer','app_log','ui_set','replay_bundle')),
  rel_path        TEXT NOT NULL UNIQUE,
  sha256          TEXT NOT NULL CHECK (length(sha256) = 64),   -- all zeros: the file was not read
  bytes           INTEGER NOT NULL CHECK (bytes >= 0),
  rows_loaded     INTEGER NOT NULL CHECK (rows_loaded >= 0),
  rows_rejected   INTEGER NOT NULL DEFAULT 0 CHECK (rows_rejected >= 0)
) STRICT;

-- ---------- builds ----------

CREATE TABLE kohbor_build (
  kohbor_build_id INTEGER PRIMARY KEY,
  build_key       TEXT NOT NULL UNIQUE,     -- exe_sha256, else version|sha|dirty|build_date
  app_version     TEXT NOT NULL,
  git_sha         TEXT,                     -- git_sha_short
  git_dirty       INTEGER CHECK (git_dirty IN (0,1)),
  build_date      TEXT,
  profile         TEXT NOT NULL CHECK (profile IN ('release','debug')),
  features        TEXT NOT NULL CHECK (json_valid(features)),
  exe_sha256      TEXT CHECK (length(exe_sha256) = 64)
) STRICT;

CREATE TABLE dota_build (
  dota_build_id   INTEGER PRIMARY KEY,
  build_key       TEXT NOT NULL UNIQUE,     -- client|server|source_revision|steam_build_id
  client_version  INTEGER NOT NULL,         -- steam.inf ClientVersion
  server_version  INTEGER NOT NULL,         -- steam.inf ServerVersion
  source_revision INTEGER NOT NULL,         -- steam.inf SourceRevision
  version_date    TEXT,
  version_time    TEXT,
  steam_build_id  INTEGER                   -- appmanifest_570.acf "buildid" line only
) STRICT;

-- ---------- run, match, capture ----------

CREATE TABLE run (                          -- one app process with the recorder on
  run_id          TEXT PRIMARY KEY,
  kohbor_build_id INTEGER NOT NULL REFERENCES kohbor_build,
  started_utc_ms  INTEGER NOT NULL,
  ended_utc_ms    INTEGER CHECK (ended_utc_ms >= started_utc_ms),
  end_reason      TEXT,                     -- stop_reason of its last recording
  ui_run_id       TEXT,                     -- LAB-003 run id of the same process
  os_build        TEXT
) STRICT;

CREATE TABLE dota_match (
  match_id        TEXT PRIMARY KEY CHECK (match_id NOT GLOB '*[^0-9]*' AND match_id GLOB '[1-9]*')
) STRICT;

CREATE TABLE capture (                      -- one continuous recording of one game
  capture_id           TEXT PRIMARY KEY,    -- <run_id>.mNN
  run_id               TEXT NOT NULL REFERENCES run ON DELETE CASCADE,
  match_id             TEXT REFERENCES dota_match,   -- from map.matchid; NULL: the game gave no id
  dota_build_id        INTEGER REFERENCES dota_build,
  dota_build_state     TEXT NOT NULL CHECK (dota_build_state IN ('read','changed_during_capture','unavailable')),
  gsi_provider_version INTEGER,             -- provider.version; not the game build
  hero                 TEXT,
  team                 TEXT,
  started_utc_ms       INTEGER NOT NULL,
  ended_utc_ms         INTEGER CHECK (ended_utc_ms >= started_utc_ms),
  stop_reason          TEXT,
  has_footer           INTEGER NOT NULL CHECK (has_footer IN (0,1)),
  packets_dropped      INTEGER CHECK (packets_dropped >= 0),   -- NULL: no footer, unknown
  CHECK ((dota_build_state = 'unavailable') = (dota_build_id IS NULL)),
  CHECK (has_footer = 1 OR packets_dropped IS NULL)
) STRICT;
CREATE INDEX capture_run ON capture (run_id);
CREATE INDEX capture_match ON capture (match_id);
CREATE INDEX capture_dota ON capture (dota_build_id);

-- ---------- GSI ----------

CREATE TABLE gsi_packet (
  capture_id  TEXT NOT NULL REFERENCES capture ON DELETE CASCADE,
  seq         INTEGER NOT NULL CHECK (seq >= 0),
  ts_utc_ms   INTEGER NOT NULL,
  mono_ms     INTEGER NOT NULL,
  game_clock  INTEGER,                      -- map.clock_time, negative before the horn
  game_state  TEXT,
  paused      INTEGER CHECK (paused IN (0,1)),
  body        TEXT NOT NULL CHECK (json_valid(body)),   -- payload after redaction at load
  PRIMARY KEY (capture_id, seq)
) STRICT;
CREATE INDEX gsi_packet_clock ON gsi_packet (capture_id, game_clock);
CREATE INDEX gsi_packet_ts ON gsi_packet (capture_id, ts_utc_ms);

CREATE TABLE gsi_field (
  field_id INTEGER PRIMARY KEY,
  path     TEXT NOT NULL UNIQUE             -- dotted leaf path, for example 'player.gold'
) STRICT;

CREATE TABLE gsi_change (                   -- a row only when a leaf changes
  capture_id TEXT NOT NULL,
  field_id   INTEGER NOT NULL REFERENCES gsi_field,
  seq        INTEGER NOT NULL,
  op         TEXT NOT NULL CHECK (op IN ('set','removed')),
  value      ANY,
  PRIMARY KEY (capture_id, field_id, seq),
  FOREIGN KEY (capture_id, seq) REFERENCES gsi_packet ON DELETE CASCADE,
  CHECK (op = 'set' OR value IS NULL)
) STRICT, WITHOUT ROWID;
CREATE INDEX gsi_change_field ON gsi_change (field_id, capture_id);
CREATE INDEX gsi_change_seq ON gsi_change (capture_id, seq);

-- ---------- app log ----------

CREATE TABLE log_event (
  log_id       INTEGER PRIMARY KEY,
  file_id      INTEGER NOT NULL REFERENCES ingest_file,
  line_no      INTEGER NOT NULL,
  run_id       TEXT REFERENCES run ON DELETE CASCADE,
  capture_id   TEXT REFERENCES capture ON DELETE CASCADE,
  ts_utc_ms    INTEGER NOT NULL,
  game_clock   INTEGER,                     -- from the last packet at or before ts, at most 5 s earlier
  clock_gap_ms INTEGER CHECK (clock_gap_ms >= 0),
  level        TEXT NOT NULL,
  module       TEXT NOT NULL,
  event        TEXT NOT NULL,               -- the log line's event name, e.g. 'clip_played'
  msg          TEXT NOT NULL,               -- prose
  event_id     TEXT,                        -- fields.event_id: id from contracts/event-catalog.json
  fields       TEXT NOT NULL CHECK (json_valid(fields)),
  UNIQUE (file_id, line_no),
  CHECK (game_clock IS NULL OR clock_gap_ms IS NOT NULL)
) STRICT;
CREATE INDEX log_event_capture ON log_event (capture_id, ts_utc_ms);
CREATE INDEX log_event_name ON log_event (module, event);
CREATE INDEX log_event_event ON log_event (event_id);

-- ---------- UI evidence (references only, no image bytes) ----------

CREATE TABLE ui_set (
  set_id         TEXT PRIMARY KEY,          -- LAB-003 evidence id
  run_id         TEXT REFERENCES run ON DELETE CASCADE,     -- recorder run, NULL outside a recording
  capture_id     TEXT REFERENCES capture ON DELETE CASCADE,
  ui_run_id      TEXT NOT NULL,             -- LAB-003 run id
  ts_utc_ms      INTEGER NOT NULL,
  game_clock     INTEGER,
  trigger_kind   TEXT NOT NULL,             -- the first trigger
  trigger_detail TEXT NOT NULL CHECK (json_valid(trigger_detail)),   -- every trigger: [{kind, detail}]
  host_phase     TEXT,
  page           TEXT,                      -- renderer reported
  layout_mode    TEXT                       -- renderer reported
) STRICT;
CREATE INDEX ui_set_capture ON ui_set (capture_id, ts_utc_ms);

CREATE TABLE ui_artifact (
  set_id      TEXT NOT NULL REFERENCES ui_set ON DELETE CASCADE,
  artifact_id TEXT NOT NULL,
  role        TEXT NOT NULL,
  rel_path    TEXT NOT NULL,
  sha256      TEXT CHECK (length(sha256) = 64),
  bytes       INTEGER CHECK (bytes >= 0),
  PRIMARY KEY (set_id, artifact_id)
) STRICT;

-- ---------- replay (absent row in replay = no bundle on disk) ----------

CREATE TABLE replay (
  match_id       TEXT PRIMARY KEY REFERENCES dota_match ON DELETE CASCADE,
  state          TEXT NOT NULL CHECK (state IN ('parse_failed','parsed')),
  build_num      INTEGER,                   -- as the replay reports it; relation to client_version unverified
  server_build   TEXT,
  patch          TEXT,
  engine_version TEXT,
  bundle_schema  TEXT,
  game_mode      INTEGER,
  duration_s     REAL,
  winner         TEXT CHECK (winner IN ('radiant','dire')),
  dem_sha256     TEXT
) STRICT;

CREATE TABLE replay_hero (                  -- hero ids only; names are never loaded
  match_id TEXT NOT NULL REFERENCES replay ON DELETE CASCADE,
  pid      INTEGER NOT NULL,
  hero     TEXT NOT NULL,
  team     INTEGER NOT NULL,
  is_own   INTEGER CHECK (is_own IN (0,1)), -- NULL: could not be matched to the GSI hero
  PRIMARY KEY (match_id, pid)
) STRICT;

-- The clock of the replay tables is the replay's own. That it equals map.clock_time is UNVERIFIED.
CREATE TABLE replay_sample (
  match_id   TEXT NOT NULL,
  pid        INTEGER NOT NULL,
  game_clock INTEGER NOT NULL,              -- match.t0 + index in the per-second series
  x REAL, y REAL, hp REAL, mhp REAL, mp REAL, mmp REAL,
  lvl INTEGER,
  alive INTEGER CHECK (alive IN (0,1)),
  PRIMARY KEY (match_id, pid, game_clock),
  FOREIGN KEY (match_id, pid) REFERENCES replay_hero ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX replay_sample_clock ON replay_sample (match_id, game_clock);

CREATE TABLE replay_death (
  match_id   TEXT NOT NULL,
  pid        INTEGER NOT NULL,
  game_clock REAL NOT NULL,
  killer     TEXT,                          -- only an npc_ unit or hero id
  gold_lost  INTEGER,
  data       TEXT NOT NULL CHECK (json_valid(data)),
  FOREIGN KEY (match_id, pid) REFERENCES replay_hero ON DELETE CASCADE
) STRICT;
CREATE INDEX replay_death_clock ON replay_death (match_id, game_clock);

CREATE TABLE replay_blob (                  -- the other series of the bundle
  match_id TEXT NOT NULL REFERENCES replay ON DELETE CASCADE,
  pid      INTEGER,                         -- NULL: match or world level
  name     TEXT NOT NULL,                   -- bundle key: eco, abil, inv, casts, buys, tracks, runes, draft ...
  data     TEXT NOT NULL CHECK (json_valid(data))
) STRICT;
CREATE INDEX replay_blob_key ON replay_blob (match_id, name);

-- ---------- acceptance signals (never a verdict) ----------

CREATE TABLE ac_check (
  capture_id   TEXT NOT NULL REFERENCES capture ON DELETE CASCADE,
  criterion_id TEXT NOT NULL,               -- id from contracts/requirements.json
  outcome      TEXT NOT NULL CHECK (outcome IN ('signal_seen','signal_not_seen','needs_owner','not_run')),
  tool_version TEXT NOT NULL,
  evidence     TEXT NOT NULL CHECK (json_valid(evidence)),
  PRIMARY KEY (capture_id, criterion_id, tool_version)
) STRICT;
CREATE INDEX ac_check_criterion ON ac_check (criterion_id);

-- ---------- views ----------

CREATE VIEW v_capture AS
SELECT c.capture_id, c.run_id, c.match_id, c.hero, c.team, c.started_utc_ms, c.ended_utc_ms,
       (c.ended_utc_ms - c.started_utc_ms) / 1000 AS duration_s,
       c.stop_reason, c.has_footer, c.packets_dropped,
       k.kohbor_build_id, k.app_version, k.git_sha, k.git_dirty, k.profile, k.exe_sha256,
       d.dota_build_id, d.client_version, d.source_revision, d.steam_build_id, c.dota_build_state,
       r.state AS replay_state, r.build_num AS replay_build_num, r.patch, r.winner
FROM capture c
JOIN run USING (run_id)
JOIN kohbor_build k USING (kohbor_build_id)
LEFT JOIN dota_build d USING (dota_build_id)
LEFT JOIN replay r USING (match_id);

-- Typed columns for the common questions. The paths are defined in docs/data/*.json;
-- any other path is in gsi_change or body.
CREATE VIEW v_player AS
SELECT capture_id, seq, ts_utc_ms, game_clock, game_state, paused,
       body ->> '$.hero.level'            AS level,
       body ->> '$.hero.health'           AS health,
       body ->> '$.hero.max_health'       AS max_health,
       body ->> '$.hero.mana'             AS mana,
       body ->> '$.hero.alive'            AS alive,
       body ->> '$.hero.xpos'             AS x,
       body ->> '$.hero.ypos'             AS y,
       body ->> '$.hero.respawn_seconds'  AS respawn_s,
       body ->> '$.hero.buyback_cost'     AS buyback_cost,
       body ->> '$.hero.buyback_cooldown' AS buyback_cooldown,
       body ->> '$.player.gold'           AS gold,
       body ->> '$.player.gpm'            AS gpm,
       body ->> '$.player.xpm'            AS xpm,
       body ->> '$.player.kills'          AS kills,
       body ->> '$.player.deaths'         AS deaths,
       body ->> '$.player.assists'        AS assists,
       body ->> '$.player.last_hits'      AS last_hits,
       body ->> '$.player.denies'         AS denies
FROM gsi_packet;

-- objective_alert_shown has kind/tone/lead_s (comma-joined seconds or 'spawn'); clip_played has
-- event_id; risk_alert has meter/visible/baseline. A column a line does not carry is NULL.
CREATE VIEW v_alert AS
SELECT capture_id, ts_utc_ms, game_clock, clock_gap_ms, event_id,
       CASE event WHEN 'objective_alert_shown' THEN 'objective'
                  WHEN 'clip_played' THEN 'audio'
                  ELSE 'risk' END AS alert_type,
       fields ->> 'kind'   AS kind,
       fields ->> 'tone'   AS tone,
       fields ->> 'lead_s' AS lead_s,
       fields
FROM log_event
WHERE (module = 'objectives' AND event = 'objective_alert_shown')
   OR (module = 'audio' AND event = 'clip_played')
   OR (module = 'capture_host' AND event = 'risk_alert');

CREATE VIEW v_timeline AS
SELECT capture_id, ts_utc_ms, game_clock, 'gsi' AS source, f.path AS kind,
       CASE g.op WHEN 'removed' THEN NULL ELSE g.value END AS detail
FROM gsi_change g JOIN gsi_field f USING (field_id) JOIN gsi_packet p USING (capture_id, seq)
UNION ALL
SELECT capture_id, ts_utc_ms, game_clock, 'log', module || '/' || event, fields FROM log_event
UNION ALL
SELECT capture_id, ts_utc_ms, game_clock, 'ui', t.value ->> 'kind', set_id
FROM ui_set, json_each(ui_set.trigger_detail) t
UNION ALL
SELECT c.capture_id, NULL, CAST(d.game_clock AS INTEGER), 'replay', 'death/' || h.hero, d.data
FROM replay_death d JOIN replay_hero h USING (match_id, pid) JOIN capture c USING (match_id);

CREATE VIEW v_field_coverage AS             -- which GSI paths each Dota build actually sent
SELECT d.client_version, f.path, COUNT(DISTINCT g.capture_id) AS captures
FROM gsi_change g
JOIN gsi_field f USING (field_id)
JOIN capture c USING (capture_id)
JOIN dota_build d USING (dota_build_id)
GROUP BY d.client_version, f.path;
