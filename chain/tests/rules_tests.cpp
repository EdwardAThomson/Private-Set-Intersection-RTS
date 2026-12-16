#include "rules.hpp"

#include <gtest/gtest.h>

#include <string>

namespace psirts
{
namespace
{

/* Stands in for the game's own reading of greetings.  Here a greeting's first byte is its seat, its second its
   settings and its third the player's key; the match is named by the two keys.  */
class FakeGreetings : public Greetings
{
public:

  bool
  Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const override
  {
    if (host[0] != 0 || guest[0] != 1 || host[1] != guest[1])
      return false;
    matchId.assign (32, host[2]);
    matchId[31] = guest[2];
    return true;
  }

};

Bytes
Greeting (uint8_t seat, uint8_t settings, uint8_t key)
{
  Bytes bytes (HELLO_BYTES, 0);
  bytes[0] = seat;
  bytes[1] = settings;
  bytes[2] = key;
  return bytes;
}

class RulesTests : public testing::Test
{
protected:

  sqlite3* db = nullptr;
  FakeGreetings greetings;

  RulesTests ()
  {
    EXPECT_EQ (sqlite3_open (":memory:", &db), SQLITE_OK);
    EXPECT_TRUE (SetupSchema (db));
  }

  ~RulesTests ()
  {
    sqlite3_close (db);
  }

  Rules
  TheRules ()
  {
    return Rules (db, greetings);
  }

  bool
  Host (int64_t height, const std::string& name, int64_t stake, uint8_t key = 7)
  {
    Json::Value mv (Json::objectValue);
    mv["h"]["g"] = EncodeBase64 (Greeting (0, 1, key));
    mv["h"]["s"] = static_cast<Json::Int64> (stake);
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
constexpr int CLOSED = static_cast<int> (MatchState::CLOSED);

TEST_F (RulesTests, HostingHoldsTheStake)
{
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  ASSERT_TRUE (Host (10, "alice", 30));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS - 30);
  EXPECT_EQ (OfMatch (1, "state"), OPEN);
  EXPECT_EQ (OfMatch (1, "hosted"), 10);
  /* Matches are numbered from 1 in the order they are hosted.  */
  ASSERT_TRUE (Host (10, "bob", 0));
  EXPECT_EQ (OfMatch (2, "stake_host"), 0);
  /* More than a name has cannot be staked, and the held stake is not free.  */
  EXPECT_FALSE (Host (11, "alice", 71));
  EXPECT_TRUE (Host (11, "alice", 70));
  EXPECT_FALSE (Host (12, "alice", 1));
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `matches`"), 3);
}

TEST_F (RulesTests, AMoveThatIsNotOneChangesNothing)
{
  Json::Value mv (Json::objectValue);
  mv["h"]["g"] = "not a greeting";
  mv["h"]["s"] = 5;
  EXPECT_FALSE (TheRules ().Move (10, "alice", mv));
  EXPECT_FALSE (TheRules ().Move (10, "alice", Json::Value ("h")));
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `matches`"), 0);
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `names`"), 0);
}

TEST_F (RulesTests, JoiningStartsTheMatch)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (15, "bob", 1, 30));
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 30);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  EXPECT_EQ (OfMatch (1, "joined"), 15);
  EXPECT_EQ (Number ("SELECT LENGTH (`match_id`) FROM `matches` WHERE `id` = 1"), 32);
  /* It is joined once.  */
  EXPECT_FALSE (Join (16, "carol", 1, 30));
  EXPECT_EQ (Points ("carol"), STARTING_POINTS);
}

TEST_F (RulesTests, JoinsThatAreRefused)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  /* No such match; one's own match; another stake than the host's; more than the name has.  */
  EXPECT_FALSE (Join (11, "bob", 2, 30));
  EXPECT_FALSE (Join (11, "alice", 1, 30));
  EXPECT_FALSE (Join (11, "bob", 1, 29));
  ASSERT_TRUE (Host (11, "bob", 80));
  EXPECT_FALSE (Join (12, "bob", 1, 30));
  /* Greetings that do not make a match: the wrong seat, other settings.  */
  EXPECT_FALSE (Join (12, "carol", 1, 30, Greeting (0, 1, 9)));
  EXPECT_FALSE (Join (12, "carol", 1, 30, Greeting (1, 2, 9)));
  EXPECT_EQ (OfMatch (1, "state"), OPEN);
  EXPECT_EQ (Points ("carol"), STARTING_POINTS);
  EXPECT_TRUE (Join (12, "carol", 1, 30));
}

TEST_F (RulesTests, TheSameGreetingsAreNotAMatchTwice)
{
  ASSERT_TRUE (Host (10, "alice", 5));
  ASSERT_TRUE (Join (11, "bob", 1, 5));
  ASSERT_TRUE (Host (12, "alice", 5));
  EXPECT_FALSE (Join (13, "bob", 2, 5));
  EXPECT_EQ (OfMatch (2, "state"), OPEN);
  /* Another key makes another match.  */
  EXPECT_TRUE (Join (13, "bob", 2, 5, Greeting (1, 1, 10)));
}

TEST_F (RulesTests, AnAgreedResultPaysTheWinner)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  ASSERT_TRUE (Say (500, "bob", 1, 1200, 1, 0));
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  EXPECT_EQ (OfMatch (1, "said"), 500);
  ASSERT_TRUE (Say (503, "alice", 1, 1200, 1, 0));
  EXPECT_EQ (OfMatch (1, "state"), CLOSED);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::AGREED));
  EXPECT_EQ (OfMatch (1, "loser"), 0);
  EXPECT_EQ (OfMatch (1, "turns"), 1200);
  EXPECT_EQ (OfMatch (1, "closed"), 503);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS - 30);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS + 30);
  EXPECT_EQ (OfName ("bob", "won"), 1);
  EXPECT_EQ (OfName ("alice", "lost"), 1);
  /* Nothing more is said of a closed match.  */
  EXPECT_FALSE (Say (504, "alice", 1, 1200, 0, 1));
  EXPECT_EQ (AllPoints (), 2 * STARTING_POINTS);
}

TEST_F (RulesTests, ADrawGivesTheStakesBack)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  ASSERT_TRUE (Say (500, "alice", 1, 900, 1, 1));
  ASSERT_TRUE (Say (500, "bob", 1, 900, 1, 1));
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::AGREED));
  EXPECT_EQ (OfMatch (1, "loser"), -1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
  EXPECT_EQ (OfName ("alice", "drawn"), 1);
  EXPECT_EQ (OfName ("bob", "drawn"), 1);
}

TEST_F (RulesTests, BothSayingItStoppedIsVoid)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  ASSERT_TRUE (Say (500, "alice", 1, 40, 0, 0));
  ASSERT_TRUE (Say (501, "bob", 1, 40, 0, 0));
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
  EXPECT_EQ (OfName ("alice", "unfinished"), 1);
  EXPECT_EQ (OfName ("bob", "unfinished"), 1);
}

TEST_F (RulesTests, WhoMaySayAResult)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  /* Not before it is joined, not by a stranger, and once each.  */
  EXPECT_FALSE (Say (11, "alice", 1, 10, 0, 1));
  ASSERT_TRUE (Join (12, "bob", 1, 30));
  EXPECT_FALSE (Say (13, "carol", 1, 10, 0, 1));
  EXPECT_FALSE (Say (13, "alice", 2, 10, 0, 1));
  ASSERT_TRUE (Say (13, "alice", 1, 10, 0, 1));
  EXPECT_FALSE (Say (14, "alice", 1, 10, 1, 0));
  EXPECT_EQ (OfMatch (1, "lost1_host"), 1);
}

TEST_F (RulesTests, ResultsThatDifferPayNobodyAndRunOut)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  ASSERT_TRUE (Say (500, "alice", 1, 1200, 0, 1));
  ASSERT_TRUE (Say (510, "bob", 1, 1200, 1, 0));
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  /* The same loser but another count of turns is not the same result either.  */
  ASSERT_TRUE (Host (10, "carol", 5));
  ASSERT_TRUE (Join (11, "dave", 2, 5, Greeting (1, 1, 11)));
  ASSERT_TRUE (Say (500, "carol", 2, 1200, 0, 1));
  ASSERT_TRUE (Say (500, "dave", 2, 1201, 0, 1));
  EXPECT_EQ (OfMatch (2, "state"), PLAYING);

  /* The time runs from the first saying, to the block and not before.  */
  TheRules ().EndBlock (500 + RESULT_BLOCKS - 1);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  TheRules ().EndBlock (500 + RESULT_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), CLOSED);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (OfMatch (2, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
  EXPECT_EQ (OfName ("bob", "unfinished"), 1);
  EXPECT_EQ (AllPoints (), 4 * STARTING_POINTS);
}

TEST_F (RulesTests, APlayerWhoDroppedOutHasTheGraceToAnswer)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  /* A match has no limit of its own: nothing happens however long it is played.  */
  TheRules ().EndBlock (1'000'000);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  /* Bob is gone; alice says it stopped.  Bob is back within the grace and says the same.  */
  ASSERT_TRUE (Say (1'000'001, "alice", 1, 300, 0, 0));
  TheRules ().EndBlock (1'000'001 + RESULT_BLOCKS - 1);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  ASSERT_TRUE (Say (1'000'001 + RESULT_BLOCKS, "bob", 1, 300, 0, 0));
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  /* The limit finds nothing left to do.  */
  TheRules ().EndBlock (1'000'001 + RESULT_BLOCKS);
  EXPECT_EQ (OfName ("alice", "unfinished"), 1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
}

TEST_F (RulesTests, AMatchNobodyJoinsIsClosed)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Host (20, "bob", 40));
  TheRules ().EndBlock (10 + JOIN_BLOCKS - 1);
  EXPECT_EQ (OfMatch (1, "state"), OPEN);
  TheRules ().EndBlock (10 + JOIN_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), CLOSED);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::UNJOINED));
  EXPECT_EQ (OfMatch (2, "state"), OPEN);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 40);
  /* It is not held against the host, and it cannot be joined now.  */
  EXPECT_EQ (OfName ("alice", "unfinished"), 0);
  EXPECT_FALSE (Join (10 + JOIN_BLOCKS + 1, "carol", 1, 30));
  /* A joined match is not closed by this limit.  */
  ASSERT_TRUE (Join (30, "carol", 2, 40));
  TheRules ().EndBlock (20 + JOIN_BLOCKS);
  EXPECT_EQ (OfMatch (2, "state"), PLAYING);
}

TEST_F (RulesTests, DisputeMovesAreNotActedOnYet)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  Json::Value mv (Json::objectValue);
  mv["d"]["m"] = 1;
  EXPECT_FALSE (TheRules ().Move (12, "alice", mv));
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
}

} // anonymous namespace
} // namespace psirts
