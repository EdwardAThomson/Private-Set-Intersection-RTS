#include "fixture.hpp"

namespace psirts
{
namespace
{

using RulesTests = RulesFixture;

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

} // anonymous namespace
} // namespace psirts
