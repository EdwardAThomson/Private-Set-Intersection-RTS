#ifndef PSIRTS_RULES_HPP
#define PSIRTS_RULES_HPP

#include "base64.hpp"
#include "moves.hpp"
#include "schema.hpp"

#include <json/json.h>
#include <sqlite3.h>

#include <cstdint>
#include <string>

namespace psirts
{

/** The points a name has before it has played.  */
constexpr int64_t STARTING_POINTS = 100;

/** A hosted match that nobody has joined after this many blocks is closed, and its stake goes back.  */
constexpr int64_t JOIN_BLOCKS = 1800;

/**
 * Once one player has said how a match ended, the other has this many blocks to say the same, or either to
 * dispute it.  After that the match is void and the stakes go back.  It is also the grace a player who dropped
 * out has to come back: a match has no limit of its own, and the count starts only when a player says it is over.
 */
constexpr int64_t RESULT_BLOCKS = 900;

/**
 * What the rules ask about greetings.  The answer is the game's own (psi_rts_case in libpsi_rts.a); it is an
 * interface so that the rules can be tested without it.  It must be a function of its bytes and nothing else.
 */
class Greetings
{
public:

  virtual ~Greetings () = default;

  /**
   * True if the two greetings are a host's and a guest's for one match: seats 0 and 1, one set of settings,
   * one of the game's maps.  Sets the 32 bytes that name the match.
   */
  virtual bool Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const = 0;

};

/**
 * The rules of the processor that need no replay: hosting, joining, the result both players say, the time
 * limits and the points (PLAN.md, step 3).  Everything follows from the moves, their order and the block's
 * height, so every node holds the same tables.  A move that is not allowed changes nothing.
 *
 * The moves of a dispute (dispute, show, claim) are read but not yet acted on: step 4.
 */
class Rules
{
public:

  Rules (sqlite3* db, const Greetings& greetings);

  /** Takes one move by a name in the block at `height`.  True if it changed anything.  */
  bool Move (int64_t height, const std::string& name, const Json::Value& mv);

  /** Applies the time limits at the end of the block at `height`, after its moves.  */
  void EndBlock (int64_t height);

  /** A name's free points: those not staked on an open match.  */
  int64_t Points (const std::string& name);

private:

  sqlite3* db;
  const Greetings& greetings;

  bool Host (int64_t height, const std::string& name, const HostMove& mv);
  bool Join (int64_t height, const std::string& name, const JoinMove& mv);
  bool Result (int64_t height, const std::string& name, const ResultMove& mv);

  void AddPoints (const std::string& name, int64_t points);
  void Count (const std::string& name, const char* column);
  void Close (int64_t id, int64_t height, Outcome outcome);
  void Settle (int64_t id, int64_t height);
  void Void (int64_t id, int64_t height);

};

} // namespace psirts

#endif
