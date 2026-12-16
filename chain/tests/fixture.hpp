#ifndef PSIRTS_TESTS_FIXTURE_HPP
#define PSIRTS_TESTS_FIXTURE_HPP

#include "rules.hpp"

#include <gtest/gtest.h>

#include <string>

namespace psirts
{

/* Stands in for the game.  A greeting's first byte is its seat, its second its settings and its third the
   player's key; the match is named by the two keys.  What a player shows is its seat, its key, then the turns
   played and who had lost (two bytes), which is how an honest game is ruled; 255 turns is a game that cannot be
   ruled on.  A claim is the seat it is against, that seat's key, and 1 if the message was false.  */
class FakeGame : public Game
{
public:

  /* How often it was asked to rule: the slow call, which should happen once for a dispute.  */
  mutable int ruled = 0;

  bool
  Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const override
  {
    if (host[0] != 0 || guest[0] != 1 || host[1] != guest[1])
      return false;
    matchId.assign (32, host[2]);
    matchId[31] = guest[2];
    return true;
  }

  bool
  ShownSigned (const Bytes& host, const Bytes& guest, int seat, const Bytes& shown) const override
  {
    return shown.size () == 5 && shown[0] == seat && shown[1] == (seat == 0 ? host : guest)[2];
  }

  bool
  ClaimSigned (const Bytes& host, const Bytes& guest, const Bytes& claim) const override
  {
    return claim.size () == CLAIM_BYTES && claim[0] <= 1 && claim[1] == (claim[0] == 0 ? host : guest)[2];
  }

  Ruling
  Rule (const Bytes&, const Bytes&, const Bytes& shownHost, const Bytes&, const Bytes& claims) const override
  {
    ++ruled;
    Ruling ruling;
    for (size_t at = 0; at < claims.size (); at += CLAIM_BYTES)
      if (claims[at + 2] == 1)
        {
          ruling.kind = Ruling::Kind::CHEAT;
          ruling.cheat = claims[at];
          return ruling;
        }
    if (shownHost[2] == 255)
      return ruling;
    ruling.kind = Ruling::Kind::HONEST;
    ruling.turns = shownHost[2];
    ruling.lost[0] = shownHost[3] != 0;
    ruling.lost[1] = shownHost[4] != 0;
    return ruling;
  }

};

inline Bytes
Greeting (uint8_t seat, uint8_t settings, uint8_t key)
{
  Bytes bytes (HELLO_BYTES, 0);
  bytes[0] = seat;
  bytes[1] = settings;
  bytes[2] = key;
  return bytes;
}

class RulesFixture : public testing::Test
{
protected:

  sqlite3* db = nullptr;
  FakeGame fake;
  /* The game the rules ask: the stand-in unless a test sets another.  */
  const Game* game = &fake;

  RulesFixture ()
  {
    EXPECT_EQ (sqlite3_open (":memory:", &db), SQLITE_OK);
    EXPECT_TRUE (SetupSchema (db));
  }

  ~RulesFixture ()
  {
    sqlite3_close (db);
  }

  Rules
  TheRules ()
  {
    return Rules (db, *game);
  }

  bool
  HostWith (int64_t height, const std::string& name, int64_t stake, const Bytes& greeting)
  {
    Json::Value mv (Json::objectValue);
    mv["h"]["g"] = EncodeBase64 (greeting);
    mv["h"]["s"] = static_cast<Json::Int64> (stake);
    return TheRules ().Move (height, name, mv);
  }

  bool
  Host (int64_t height, const std::string& name, int64_t stake, uint8_t key = 7)
  {
    return HostWith (height, name, stake, Greeting (0, 1, key));
  }

  bool
  Dispute (int64_t height, const std::string& name, int64_t match)
  {
    Json::Value mv (Json::objectValue);
    mv["d"]["m"] = static_cast<Json::Int64> (match);
    return TheRules ().Move (height, name, mv);
  }

  bool
  Show (int64_t height, const std::string& name, int64_t match, const Bytes& shown)
  {
    Json::Value mv (Json::objectValue);
    mv["s"]["m"] = static_cast<Json::Int64> (match);
    mv["s"]["x"] = EncodeBase64 (shown);
    return TheRules ().Move (height, name, mv);
  }

  bool
  Claim (int64_t height, const std::string& name, int64_t match, const Bytes& claims)
  {
    Json::Value mv (Json::objectValue);
    mv["c"]["m"] = static_cast<Json::Int64> (match);
    mv["c"]["x"] = EncodeBase64 (claims);
    return TheRules ().Move (height, name, mv);
  }

  bool
  Join (int64_t height, const std::string& name, int64_t match, int64_t stake, const Bytes& greeting)
  {
    Json::Value mv (Json::objectValue);
    mv["j"]["m"] = static_cast<Json::Int64> (match);
    mv["j"]["g"] = EncodeBase64 (greeting);
    mv["j"]["s"] = static_cast<Json::Int64> (stake);
    return TheRules ().Move (height, name, mv);
  }

  bool
  Join (int64_t height, const std::string& name, int64_t match, int64_t stake)
  {
    return Join (height, name, match, stake, Greeting (1, 1, 9));
  }

  bool
  Say (int64_t height, const std::string& name, int64_t match, int turns, int lost0, int lost1)
  {
    Json::Value mv (Json::objectValue);
    mv["r"]["m"] = static_cast<Json::Int64> (match);
    mv["r"]["t"] = turns;
    mv["r"]["l"].append (lost0);
    mv["r"]["l"].append (lost1);
    return TheRules ().Move (height, name, mv);
  }

  int64_t
  Points (const std::string& name)
  {
    return TheRules ().Points (name);
  }

  /* One number from the database.  */
  int64_t
  Number (const std::string& sql)
  {
    sqlite3_stmt* stmt;
    EXPECT_EQ (sqlite3_prepare_v2 (db, sql.c_str (), -1, &stmt, nullptr), SQLITE_OK);
    EXPECT_EQ (sqlite3_step (stmt), SQLITE_ROW);
    const int64_t value = sqlite3_column_type (stmt, 0) == SQLITE_NULL ? -1 : sqlite3_column_int64 (stmt, 0);
    sqlite3_finalize (stmt);
    return value;
  }

  int64_t
  OfMatch (int64_t id, const std::string& column)
  {
    return Number ("SELECT `" + column + "` FROM `matches` WHERE `id` = " + std::to_string (id));
  }

  int64_t
  OfName (const std::string& name, const std::string& column)
  {
    return Number ("SELECT `" + column + "` FROM `names` WHERE `name` = '" + name + "'");
  }

  /* All the points there are: free ones, and stakes held by matches not yet closed.  */
  int64_t
  AllPoints ()
  {
    return Number ("SELECT (SELECT COALESCE (SUM (`points`), 0) FROM `names`)"
                   " + (SELECT COALESCE (SUM (`stake_host` + COALESCE (`stake_guest`, 0)), 0)"
                   "    FROM `matches` WHERE `state` != 3)");
  }

};

constexpr int OPEN = static_cast<int> (MatchState::OPEN);
constexpr int PLAYING = static_cast<int> (MatchState::PLAYING);
constexpr int DISPUTED = static_cast<int> (MatchState::DISPUTED);
constexpr int CLOSED = static_cast<int> (MatchState::CLOSED);

} // namespace psirts

#endif
