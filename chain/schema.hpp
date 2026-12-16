#ifndef PSIRTS_SCHEMA_HPP
#define PSIRTS_SCHEMA_HPP

#include <sqlite3.h>

namespace psirts
{

/** The states a match goes through (the `state` column of `matches`).  */
enum class MatchState : int
{
  /* Hosted, and waiting for a second player.  */
  OPEN = 0,
  /* Joined: being played, off the chain.  */
  PLAYING = 1,
  /* Disputed: both players must show, and either may hold up entries.  */
  DISPUTED = 2,
  /* Over, with nothing more to come: paid, void, or closed unjoined.  */
  CLOSED = 3,
};

/** How a closed match ended (the `outcome` column of `matches`).  */
enum class Outcome : int
{
  NONE = 0,
  /* Nobody joined; the host's stake went back.  */
  UNJOINED = 1,
  /* Both players said the same result.  */
  AGREED = 2,
  /* A dispute found the game honest, and it was paid as it stood.  */
  RULED = 3,
  /* A dispute found a false message or a wrong key; `loser` cheated.  */
  FRAUD = 4,
  /* A dispute in which `loser` did not show.  */
  NOT_SHOWN = 5,
  /* Not finished, and nobody at fault that can be shown: stakes went back.  */
  VOID = 6,
};

/**
 * Sets the tables up in a database that may already have them.  The text of the schema is in schema.cpp.
 * Returns false if SQLite refuses it.
 */
bool SetupSchema (sqlite3* db);

} // namespace psirts

#endif
