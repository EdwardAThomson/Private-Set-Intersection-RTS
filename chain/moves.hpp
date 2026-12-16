#ifndef PSIRTS_MOVES_HPP
#define PSIRTS_MOVES_HPP

#include "base64.hpp"

#include <json/json.h>

#include <array>
#include <cstdint>
#include <optional>
#include <variant>

namespace psirts
{

/** The game's id on the chain: moves come under it.  */
constexpr const char* GAME_ID = "psirts";

/** A greeting is this long exactly (split::sign::Hello with its signature).  */
constexpr size_t HELLO_BYTES = 173;
/** A claim is this long exactly (psi_rts.h, PSI_RTS_CLAIM_BYTES).  */
constexpr size_t CLAIM_BYTES = 102;
/** The most claims one move may hold.  More go in another move.  */
constexpr size_t MAX_CLAIMS_PER_MOVE = 64;
/** The most bytes of what a player shows that are taken: room for hours of orders.  */
constexpr size_t MAX_SHOWN_BYTES = 1 << 20;
/** The most points a player may stake on a match.  */
constexpr int64_t MAX_STAKE = 1'000'000;

/**
 * The six moves (PLAN.md).  As JSON each is an object with one key, the move's letter, and under it an object
 * with exactly that move's fields:
 *
 *   {"h": {"g": GREETING, "s": STAKE}}                 host a match
 *   {"j": {"m": MATCH, "g": GREETING, "s": STAKE}}     join one
 *   {"r": {"m": MATCH, "t": TURNS, "l": [0, 1]}}       say how it ended: turns played, and 1 for each who lost
 *   {"d": {"m": MATCH}}                                dispute it
 *   {"s": {"m": MATCH, "x": SHOWN}}                    show the master key and orders
 *   {"c": {"m": MATCH, "x": CLAIMS}}                   hold up entries of the record
 *
 * MATCH is the number the processor gave the match when it was hosted.  GREETING, SHOWN and CLAIMS are bytes
 * as base64.  What the bytes say is not looked at here: this is the shape of a move and no more.
 */
struct HostMove
{
  Bytes greeting;
  int64_t stake;
};

struct JoinMove
{
  int64_t match;
  Bytes greeting;
  int64_t stake;
};

struct ResultMove
{
  int64_t match;
  uint32_t turns;
  std::array<bool, 2> lost;
};

struct DisputeMove
{
  int64_t match;
};

struct ShowMove
{
  int64_t match;
  Bytes shown;
};

struct ClaimMove
{
  int64_t match;
  /** A whole number of claims, CLAIM_BYTES each, one after another.  */
  Bytes claims;
};

using Move = std::variant<HostMove, JoinMove, ResultMove, DisputeMove, ShowMove, ClaimMove>;

/**
 * Reads one move, or nothing if it is not exactly one of the six.  Anything out of place refuses the whole
 * move: a field too many, a number that is not a whole number or is out of range, base64 that is not the one
 * way of writing its bytes, bytes of the wrong length.
 */
std::optional<Move> ParseMove (const Json::Value& mv);

} // namespace psirts

#endif
