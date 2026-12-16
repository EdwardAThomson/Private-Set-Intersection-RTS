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
 * In a dispute each player has this many blocks to show its master key and orders.  One who has not by then
 * loses its stake to the one who has; if neither has, the match is void.
 */
constexpr int64_t SHOW_BLOCKS = 900;

/**
 * Once both have shown, either has this many blocks to hold up entries of the record: a player can only find
 * the other's false message after it has seen what the other shows.  Then the game rules.
 */
constexpr int64_t CLAIM_BLOCKS = 900;

/** The most claims kept for one match.  One false entry is enough; this is room to spare.  */
constexpr int64_t MAX_CLAIMS_PER_MATCH = 256;

/** How a dispute is ruled.  */
struct Ruling
{
  enum class Kind
  {
    /* Every message judged was honest: `turns` were played, and `lost` says who had lost by then.  */
    HONEST,
    /* The player in seat `cheat` sent a false message or showed a key that is not the one it promised.  */
    CHEAT,
    /* The game cannot say: the stakes go back.  */
    NONE,
  };

  Kind kind = Kind::NONE;
  uint32_t turns = 0;
  bool lost[2] = {false, false};
  int cheat = 0;
};

/**
 * What the rules ask the game itself.  The answers are the game's own (libpsi_rts.a, through LibGame); it is
 * an interface so that the rules can be tested without it.  Each answer must be a function of the bytes handed
 * in and nothing else, or nodes would disagree.
 */
class Game
{
public:

  virtual ~Game () = default;

  /**
   * True if the two greetings are a host's and a guest's for one match: seats 0 and 1, one set of settings,
   * one of the game's maps.  Sets the 32 bytes that name the match.
   */
  virtual bool Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const = 0;

  /** True if `shown` is what the player in `seat` shows, signed by that player for the greetings' match.  */
  virtual bool ShownSigned (const Bytes& host, const Bytes& guest, int seat, const Bytes& shown) const = 0;

  /** True if the claim (CLAIM_BYTES) is signed by its player for its place in the greetings' match.  */
  virtual bool ClaimSigned (const Bytes& host, const Bytes& guest, const Bytes& claim) const = 0;

  /**
   * Rules a dispute from what both show (each already found signed) and the claims kept, one after another
   * in the order they came.  This replays the match, so it is the slow call: once for a dispute.
   */
  virtual Ruling Rule (const Bytes& host, const Bytes& guest, const Bytes& shownHost, const Bytes& shownGuest,
                       const Bytes& claims) const = 0;

};

/**
 * The rules of the processor: hosting, joining, the result both players say, disputes, the time limits and
 * the points (PLAN.md).  Everything follows from the moves, their order and the block's height, so every node
 * holds the same tables.  A move that is not allowed changes nothing.
 */
class Rules
{
public:

  Rules (sqlite3* db, const Game& game);

  /** Takes one move by a name in the block at `height`.  True if it changed anything.  */
  bool Move (int64_t height, const std::string& name, const Json::Value& mv);

  /** Applies the time limits at the end of the block at `height`, after its moves.  */
  void EndBlock (int64_t height);

  /** A name's free points: those not staked on an open match.  */
  int64_t Points (const std::string& name);

private:

  sqlite3* db;
  const Game& game;

  bool Host (int64_t height, const std::string& name, const HostMove& mv);
  bool Join (int64_t height, const std::string& name, const JoinMove& mv);
  bool Result (int64_t height, const std::string& name, const ResultMove& mv);
  bool Dispute (int64_t height, const std::string& name, const DisputeMove& mv);
  bool Show (int64_t height, const std::string& name, const ShowMove& mv);
  bool Claim (const std::string& name, const ClaimMove& mv);

  void AddPoints (const std::string& name, int64_t points);
  void Count (const std::string& name, const char* column);
  void Close (int64_t id, int64_t height, Outcome outcome);
  void Settle (int64_t id, int64_t height);
  void Pay (int64_t id, int64_t height, const bool lost[2], int64_t turns, Outcome outcome);
  void Forfeit (int64_t id, int64_t height, int seat, Outcome outcome);
  void Void (int64_t id, int64_t height);
  void RuleOn (int64_t id, int64_t height);

};

} // namespace psirts

#endif
