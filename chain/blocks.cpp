#include "blocks.hpp"

#include "schema.hpp"

#include <string>

namespace psirts
{

void
ProcessBlock (sqlite3* db, const Game& game, const Json::Value& blockData)
{
  const Json::Value& block = blockData["block"];
  if (!block.isObject () || !block["height"].isUInt64 ())
    return;
  const int64_t height = static_cast<int64_t> (block["height"].asUInt64 ());

  Rules rules (db, game);
  const Json::Value& moves = blockData["moves"];
  if (moves.isArray ())
    for (const Json::Value& entry : moves)
      {
        if (!entry.isObject () || !entry["name"].isString ())
          continue;
        rules.Move (height, entry["name"].asString (), entry["move"]);
      }
  rules.EndBlock (height);
}

namespace
{

const char*
StateWord (int64_t state)
{
  switch (static_cast<MatchState> (state))
    {
    case MatchState::OPEN:
      return "open";
    case MatchState::PLAYING:
      return "playing";
    case MatchState::DISPUTED:
      return "disputed";
    case MatchState::CLOSED:
      return "closed";
    }
  return "unknown";
}

Json::Value
OutcomeWord (int64_t outcome)
{
  switch (static_cast<Outcome> (outcome))
    {
    case Outcome::NONE:
      return Json::Value ();
    case Outcome::UNJOINED:
      return "unjoined";
    case Outcome::AGREED:
      return "agreed";
    case Outcome::RULED:
      return "ruled";
    case Outcome::FRAUD:
      return "fraud";
    case Outcome::NOT_SHOWN:
      return "notshown";
    case Outcome::VOID:
      return "void";
    }
  return Json::Value ();
}

/* A column as a number, or null.  */
Json::Value
Number (sqlite3_stmt* stmt, int column)
{
  if (sqlite3_column_type (stmt, column) == SQLITE_NULL)
    return Json::Value ();
  return static_cast<Json::Int64> (sqlite3_column_int64 (stmt, column));
}

Json::Value
Text (sqlite3_stmt* stmt, int column)
{
  const unsigned char* text = sqlite3_column_text (stmt, column);
  if (text == nullptr)
    return Json::Value ();
  return std::string (reinterpret_cast<const char*> (text));
}

Bytes
Blob (sqlite3_stmt* stmt, int column)
{
  const auto* data = static_cast<const uint8_t*> (sqlite3_column_blob (stmt, column));
  if (data == nullptr)
    return Bytes ();
  return Bytes (data, data + sqlite3_column_bytes (stmt, column));
}

Json::Value
Base64OrNull (sqlite3_stmt* stmt, int column)
{
  if (sqlite3_column_type (stmt, column) == SQLITE_NULL)
    return Json::Value ();
  return EncodeBase64 (Blob (stmt, column));
}

Json::Value
HexOrNull (sqlite3_stmt* stmt, int column)
{
  if (sqlite3_column_type (stmt, column) == SQLITE_NULL)
    return Json::Value ();
  static const char DIGITS[] = "0123456789abcdef";
  std::string hex;
  for (const uint8_t byte : Blob (stmt, column))
    {
      hex.push_back (DIGITS[byte >> 4]);
      hex.push_back (DIGITS[byte & 15]);
    }
  return hex;
}

} // anonymous namespace

Json::Value
StateJson (sqlite3* db)
{
  Json::Value state (Json::objectValue);
  sqlite3_stmt* stmt = nullptr;

  Json::Value names (Json::arrayValue);
  if (sqlite3_prepare_v2 (db, "SELECT `name`, `points`, `won`, `lost`, `drawn`, `unfinished`, `frauds`"
                              " FROM `names` ORDER BY `name`", -1, &stmt, nullptr) == SQLITE_OK)
    while (sqlite3_step (stmt) == SQLITE_ROW)
      {
        Json::Value name (Json::objectValue);
        name["name"] = Text (stmt, 0);
        name["points"] = Number (stmt, 1);
        name["won"] = Number (stmt, 2);
        name["lost"] = Number (stmt, 3);
        name["drawn"] = Number (stmt, 4);
        name["unfinished"] = Number (stmt, 5);
        name["frauds"] = Number (stmt, 6);
        names.append (name);
      }
  sqlite3_finalize (stmt);
  state["names"] = names;

  Json::Value matches (Json::arrayValue);
  stmt = nullptr;
  if (sqlite3_prepare_v2 (db, "SELECT `id`, `state`, `outcome`, `host`, `guest`, `stake_host`, `greeting_host`,"
                              " `greeting_guest`, `match_id`, `hosted`, `joined`, `disputed`, `closed`,"
                              " `said_host`, `said_guest`, `shown_host`, `shown_guest`,"
                              " (SELECT COUNT(*) FROM `claims` WHERE `match` = `matches`.`id`), `loser`, `turns`"
                              " FROM `matches` ORDER BY `id`", -1, &stmt, nullptr) == SQLITE_OK)
    while (sqlite3_step (stmt) == SQLITE_ROW)
      {
        Json::Value match (Json::objectValue);
        match["id"] = Number (stmt, 0);
        match["state"] = StateWord (sqlite3_column_int64 (stmt, 1));
        match["outcome"] = OutcomeWord (sqlite3_column_int64 (stmt, 2));
        match["host"] = Text (stmt, 3);
        match["guest"] = Text (stmt, 4);
        match["stake"] = Number (stmt, 5);
        match["greetings"].append (Base64OrNull (stmt, 6));
        match["greetings"].append (Base64OrNull (stmt, 7));
        match["matchid"] = HexOrNull (stmt, 8);
        match["hosted"] = Number (stmt, 9);
        match["joined"] = Number (stmt, 10);
        match["disputed"] = Number (stmt, 11);
        match["closed"] = Number (stmt, 12);
        match["said"].append (sqlite3_column_int64 (stmt, 13) != 0);
        match["said"].append (sqlite3_column_int64 (stmt, 14) != 0);
        match["shown"].append (sqlite3_column_type (stmt, 15) != SQLITE_NULL);
        match["shown"].append (sqlite3_column_type (stmt, 16) != SQLITE_NULL);
        /* What each showed, while the dispute is open: the other's machine replays it to find a false entry.  */
        const bool disputed = sqlite3_column_int64 (stmt, 1) == static_cast<int> (MatchState::DISPUTED);
        match["showing"].append (disputed ? Base64OrNull (stmt, 15) : Json::Value ());
        match["showing"].append (disputed ? Base64OrNull (stmt, 16) : Json::Value ());
        match["claims"] = Number (stmt, 17);
        match["loser"] = Number (stmt, 18);
        match["turns"] = Number (stmt, 19);
        matches.append (match);
      }
  sqlite3_finalize (stmt);
  state["matches"] = matches;

  return state;
}

} // namespace psirts
