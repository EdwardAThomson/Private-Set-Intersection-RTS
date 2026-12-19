#ifndef PSIRTS_BLOCKS_HPP
#define PSIRTS_BLOCKS_HPP

#include "rules.hpp"

#include <json/json.h>
#include <sqlite3.h>

namespace psirts
{

/**
 * Takes one block as the framework hands it over:
 *
 *   {"block": {"height": N, ...}, "moves": [{"name": NAME, "move": MOVE, ...}, ...]}
 *
 * Each move is put to the rules in the block's order, and then the time limits are applied.  A move that is
 * not one of the game's, or is not allowed, changes nothing; nothing a name can send stops the block.
 */
void ProcessBlock (sqlite3* db, const Game& game, const Json::Value& blockData);

/**
 * The whole state for a client to read:
 *
 *   {"names": [{"name", "points", "won", "lost", "drawn", "unfinished", "frauds"}, ...],
 *    "matches": [{"id", "state", "outcome", "host", "guest", "stake", "greetings": [HOST, GUEST],
 *                 "matchid", "hosted", "joined", "disputed", "closed", "said": [bool, bool],
 *                 "shown": [bool, bool], "showing": [HOST, GUEST], "claims", "loser", "turns"}, ...]}
 *
 * Names are in the order of their names and matches of their numbers.  States and outcomes are words
 * ("open", "playing", "disputed", "closed"; "agreed", "ruled", "fraud", "notshown", "void", "unjoined").
 * Greetings are base64, as in a move, so that a player who would join can read the host's.  "showing" is what
 * each player showed, as base64, while a dispute is open and null otherwise: the other player's machine
 * replays it to find a false entry.  What is not yet known is null.
 */
Json::Value StateJson (sqlite3* db);

} // namespace psirts

#endif
