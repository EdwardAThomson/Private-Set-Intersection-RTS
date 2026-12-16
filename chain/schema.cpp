#include "schema.hpp"

namespace psirts
{

namespace
{

/* Every table is read and written in a fixed order by the rules, so that every node holds the same bytes.
   Nothing here depends on the time or on the order moves happen to be stored in.  */
const char SCHEMA[] = R"(

  -- A name on the chain that has played, or holds points.  A name not yet here has the starting points.
  CREATE TABLE IF NOT EXISTS `names` (
    `name` TEXT PRIMARY KEY,
    -- Points not staked on a match that is still open.
    `points` INTEGER NOT NULL,
    `won` INTEGER NOT NULL DEFAULT 0,
    `lost` INTEGER NOT NULL DEFAULT 0,
    `drawn` INTEGER NOT NULL DEFAULT 0,
    -- Matches that ended void, counted against both players so that a habit shows.
    `unfinished` INTEGER NOT NULL DEFAULT 0,
    -- Disputes this name lost for a false message, a wrong key, or not showing.
    `frauds` INTEGER NOT NULL DEFAULT 0
  ) WITHOUT ROWID;

  -- A match, from the move that hosts it.  `id` is the number moves name it by.
  CREATE TABLE IF NOT EXISTS `matches` (
    `id` INTEGER PRIMARY KEY,
    `state` INTEGER NOT NULL,
    `outcome` INTEGER NOT NULL DEFAULT 0,
    -- Seat 0 is the host and seat 1 the player who joined.
    `host` TEXT NOT NULL,
    `guest` TEXT NULL,
    `greeting_host` BLOB NOT NULL,
    `greeting_guest` BLOB NULL,
    `stake_host` INTEGER NOT NULL,
    `stake_guest` INTEGER NULL,
    -- The 32 bytes both greetings give, once there are two.
    `match_id` BLOB NULL,
    -- Block heights: when it was hosted, joined, disputed and closed.
    `hosted` INTEGER NOT NULL,
    `joined` INTEGER NULL,
    `disputed` INTEGER NULL,
    `closed` INTEGER NULL,
    -- The height at which a player first said how it ended: the other's time to answer runs from here.
    `said` INTEGER NULL,
    -- What each player said of how it ended: turns played, and whether each seat lost.
    `said_host` INTEGER NOT NULL DEFAULT 0,
    `turns_host` INTEGER NULL,
    `lost0_host` INTEGER NULL,
    `lost1_host` INTEGER NULL,
    `said_guest` INTEGER NOT NULL DEFAULT 0,
    `turns_guest` INTEGER NULL,
    `lost0_guest` INTEGER NULL,
    `lost1_guest` INTEGER NULL,
    -- The height at which the second player showed in a dispute: the time for claims runs from here.
    `shown_at` INTEGER NULL,
    -- What each player showed in a dispute.
    `shown_host` BLOB NULL,
    `shown_guest` BLOB NULL,
    -- The ruling: the seat that lost its stake (0 or 1), or NULL where nobody did.
    `loser` INTEGER NULL,
    `turns` INTEGER NULL
  );

  -- A pair of greetings makes one match and no more: signatures for it would hold in a second.
  CREATE UNIQUE INDEX IF NOT EXISTS `matches_by_match_id` ON `matches` (`match_id`);

  -- Open matches by state and age, for the time limits.
  CREATE INDEX IF NOT EXISTS `matches_by_state` ON `matches` (`state`, `id`);

  -- Entries of a record held up in a dispute, in the order they came.
  CREATE TABLE IF NOT EXISTS `claims` (
    `match` INTEGER NOT NULL,
    `seq` INTEGER NOT NULL,
    -- The seat of the player who held it up.
    `by` INTEGER NOT NULL,
    `claim` BLOB NOT NULL,
    PRIMARY KEY (`match`, `seq`)
  ) WITHOUT ROWID;

  -- Single values: the next match number.
  CREATE TABLE IF NOT EXISTS `meta` (
    `key` TEXT PRIMARY KEY,
    `value` INTEGER NOT NULL
  ) WITHOUT ROWID;

)";

} // anonymous namespace

bool
SetupSchema (sqlite3* db)
{
  return sqlite3_exec (db, SCHEMA, nullptr, nullptr, nullptr) == SQLITE_OK;
}

} // namespace psirts
