#include "fixture.hpp"

namespace psirts
{
namespace
{

/* The dispute's rules with the stand-in game: who may do what and when, and what each ending pays.  */
class DisputeTests : public RulesFixture
{
protected:

  /* What a player with the usual keys (7 hosts, 9 joins) shows: an honest game of `turns`.  */
  static Bytes
  Shown (int seat, uint8_t turns = 50, bool lost0 = false, bool lost1 = true)
  {
    return Bytes ({static_cast<uint8_t> (seat), static_cast<uint8_t> (seat == 0 ? 7 : 9), turns,
                   static_cast<uint8_t> (lost0), static_cast<uint8_t> (lost1)});
  }

  /* An entry of the record signed by the player in `against`, false or true.  */
  static Bytes
  Entry (int against, bool isFalse)
  {
    Bytes claim (CLAIM_BYTES, 0);
    claim[0] = static_cast<uint8_t> (against);
    claim[1] = against == 0 ? 7 : 9;
    claim[2] = isFalse ? 1 : 0;
    return claim;
  }

  /* Alice hosts match 1 for 30 and bob joins; both blocks are before 100.  */
  void
  Playing ()
  {
    ASSERT_TRUE (Host (10, "alice", 30));
    ASSERT_TRUE (Join (11, "bob", 1, 30));
  }

  /* The same, disputed by alice at 100 and shown by both at 110 and 120.  */
  void
  BothShown (uint8_t turns = 50, bool lost0 = false, bool lost1 = true)
  {
    Playing ();
    ASSERT_TRUE (Dispute (100, "alice", 1));
    ASSERT_TRUE (Show (110, "alice", 1, Shown (0, turns, lost0, lost1)));
    ASSERT_TRUE (Show (120, "bob", 1, Shown (1, turns, lost0, lost1)));
  }

};

TEST_F (DisputeTests, APlayerDisputesAMatchBeingPlayed)
{
  ASSERT_TRUE (Host (10, "alice", 30));
  /* Not before it is joined, and not by a stranger.  */
  EXPECT_FALSE (Dispute (11, "alice", 1));
  ASSERT_TRUE (Join (11, "bob", 1, 30));
  EXPECT_FALSE (Dispute (12, "carol", 1));
  EXPECT_FALSE (Dispute (12, "bob", 2));
  ASSERT_TRUE (Dispute (100, "bob", 1));
  EXPECT_EQ (OfMatch (1, "state"), DISPUTED);
  EXPECT_EQ (OfMatch (1, "disputed"), 100);
  /* Once, and nothing more is said of how it ended.  */
  EXPECT_FALSE (Dispute (101, "alice", 1));
  EXPECT_FALSE (Say (101, "alice", 1, 50, 0, 1));
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 30);
}

TEST_F (DisputeTests, ADisputeStopsTheTimeForAnAgreedResult)
{
  Playing ();
  ASSERT_TRUE (Say (90, "alice", 1, 50, 0, 1));
  ASSERT_TRUE (Dispute (100, "alice", 1));
  TheRules ().EndBlock (90 + RESULT_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), DISPUTED);
}

TEST_F (DisputeTests, EachPlayerShowsOnceAndOnlyItsOwn)
{
  Playing ();
  /* Not before a dispute.  */
  EXPECT_FALSE (Show (50, "alice", 1, Shown (0)));
  ASSERT_TRUE (Dispute (100, "alice", 1));
  /* The other's seat, another key, a stranger.  */
  EXPECT_FALSE (Show (101, "alice", 1, Shown (1)));
  EXPECT_FALSE (Show (101, "alice", 1, Bytes ({0, 8, 50, 0, 1})));
  EXPECT_FALSE (Show (101, "carol", 1, Shown (0)));
  ASSERT_TRUE (Show (101, "alice", 1, Shown (0)));
  EXPECT_EQ (OfMatch (1, "shown_at"), -1);
  /* What it has shown is what it is held to.  */
  EXPECT_FALSE (Show (102, "alice", 1, Shown (0, 60)));
  ASSERT_TRUE (Show (130, "bob", 1, Shown (1)));
  EXPECT_EQ (OfMatch (1, "shown_at"), 130);
  EXPECT_EQ (Number ("SELECT LENGTH (`shown_host`) + LENGTH (`shown_guest`) FROM `matches`"), 10);
}

TEST_F (DisputeTests, ThePlayerWhoDoesNotShowLosesItsStake)
{
  Playing ();
  ASSERT_TRUE (Dispute (100, "bob", 1));
  ASSERT_TRUE (Show (101, "alice", 1, Shown (0)));
  TheRules ().EndBlock (100 + SHOW_BLOCKS - 1);
  EXPECT_EQ (OfMatch (1, "state"), DISPUTED);
  TheRules ().EndBlock (100 + SHOW_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), CLOSED);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::NOT_SHOWN));
  EXPECT_EQ (OfMatch (1, "loser"), 1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS + 30);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 30);
  EXPECT_EQ (OfName ("bob", "frauds"), 1);
  EXPECT_EQ (OfName ("bob", "lost"), 1);
  EXPECT_EQ (OfName ("alice", "won"), 1);
  /* The game was never asked: nothing was replayed.  */
  EXPECT_EQ (fake.ruled, 0);
  /* Too late now.  */
  EXPECT_FALSE (Show (100 + SHOW_BLOCKS + 1, "bob", 1, Shown (1)));
  EXPECT_EQ (AllPoints (), 2 * STARTING_POINTS);
}

TEST_F (DisputeTests, ShowingInTheLastBlockCounts)
{
  Playing ();
  ASSERT_TRUE (Dispute (100, "bob", 1));
  ASSERT_TRUE (Show (101, "alice", 1, Shown (0)));
  ASSERT_TRUE (Show (100 + SHOW_BLOCKS, "bob", 1, Shown (1)));
  TheRules ().EndBlock (100 + SHOW_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), DISPUTED);
}

TEST_F (DisputeTests, ADisputeNeitherShowsInIsVoid)
{
  Playing ();
  ASSERT_TRUE (Dispute (100, "alice", 1));
  TheRules ().EndBlock (100 + SHOW_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
  EXPECT_EQ (OfName ("alice", "unfinished"), 1);
  EXPECT_EQ (OfName ("alice", "frauds"), 0);
}

TEST_F (DisputeTests, AnHonestGameIsPaidAsItStood)
{
  BothShown (50, false, true);
  TheRules ().EndBlock (120 + CLAIM_BLOCKS - 1);
  EXPECT_EQ (OfMatch (1, "state"), DISPUTED);
  EXPECT_EQ (fake.ruled, 0);
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::RULED));
  EXPECT_EQ (OfMatch (1, "loser"), 1);
  EXPECT_EQ (OfMatch (1, "turns"), 50);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS + 30);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 30);
  /* Losing a game is not cheating.  */
  EXPECT_EQ (OfName ("bob", "frauds"), 0);
  /* Ruled once, and not again in later blocks.  */
  TheRules ().EndBlock (120 + CLAIM_BLOCKS + 1);
  EXPECT_EQ (fake.ruled, 1);
}

TEST_F (DisputeTests, AnHonestGameNobodyHadLostIsVoid)
{
  BothShown (50, false, false);
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (OfName ("bob", "unfinished"), 1);
}

TEST_F (DisputeTests, AGameThatCannotBeRuledOnIsVoid)
{
  BothShown (255);
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
}

TEST_F (DisputeTests, AFalseEntryLosesTheStakeWhateverTheGameSays)
{
  /* The game as shown has bob winning; one false message of bob's is held up.  */
  BothShown (50, true, false);
  ASSERT_TRUE (Claim (125, "alice", 1, Entry (1, true)));
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::FRAUD));
  EXPECT_EQ (OfMatch (1, "loser"), 1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS + 30);
  EXPECT_EQ (OfName ("bob", "frauds"), 1);
  EXPECT_EQ (AllPoints (), 2 * STARTING_POINTS);
}

TEST_F (DisputeTests, ClaimsAreKeptInOrderIfSigned)
{
  Playing ();
  EXPECT_FALSE (Claim (50, "alice", 1, Entry (1, false)));
  ASSERT_TRUE (Dispute (100, "alice", 1));
  /* Before both have shown is not too early; a stranger may not.  */
  ASSERT_TRUE (Claim (101, "alice", 1, Entry (1, false)));
  EXPECT_FALSE (Claim (101, "carol", 1, Entry (1, false)));
  /* Two in a move.  One not signed refuses the whole move.  */
  Bytes two = Entry (0, false);
  const Bytes more = Entry (1, true);
  two.insert (two.end (), more.begin (), more.end ());
  ASSERT_TRUE (Claim (102, "bob", 1, two));
  Bytes bad = Entry (0, false);
  Bytes unsignedEntry = Entry (1, false);
  unsignedEntry[1] = 8;
  bad.insert (bad.end (), unsignedEntry.begin (), unsignedEntry.end ());
  EXPECT_FALSE (Claim (103, "bob", 1, bad));
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `claims` WHERE `match` = 1"), 3);
  EXPECT_EQ (Number ("SELECT `by` FROM `claims` WHERE `match` = 1 AND `seq` = 0"), 0);
  EXPECT_EQ (Number ("SELECT `by` FROM `claims` WHERE `match` = 1 AND `seq` = 2"), 1);
}

TEST_F (DisputeTests, AMatchKeepsOnlySoManyClaims)
{
  Playing ();
  ASSERT_TRUE (Dispute (100, "alice", 1));
  Bytes full;
  for (size_t i = 0; i < MAX_CLAIMS_PER_MOVE; ++i)
    {
      const Bytes entry = Entry (1, false);
      full.insert (full.end (), entry.begin (), entry.end ());
    }
  for (int64_t i = 0; i < MAX_CLAIMS_PER_MATCH / static_cast<int64_t> (MAX_CLAIMS_PER_MOVE); ++i)
    ASSERT_TRUE (Claim (101, "alice", 1, full));
  EXPECT_FALSE (Claim (102, "alice", 1, Entry (1, true)));
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `claims`"), MAX_CLAIMS_PER_MATCH);
}

TEST_F (DisputeTests, DisputesAreRuledInTheOrderOfTheirNumbers)
{
  /* Two disputes ripe in one block, each paid; the points still add up.  */
  BothShown (50, false, true);
  ASSERT_TRUE (Host (10, "carol", 20, 3));
  ASSERT_TRUE (Join (11, "dave", 2, 20, Greeting (1, 1, 4)));
  ASSERT_TRUE (Dispute (100, "dave", 2));
  ASSERT_TRUE (Show (110, "carol", 2, Bytes ({0, 3, 70, 1, 0})));
  ASSERT_TRUE (Show (120, "dave", 2, Bytes ({1, 4, 70, 1, 0})));
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (fake.ruled, 2);
  EXPECT_EQ (OfMatch (2, "loser"), 0);
  EXPECT_EQ (Points ("dave"), STARTING_POINTS + 20);
  EXPECT_EQ (AllPoints (), 4 * STARTING_POINTS);
}

} // anonymous namespace
} // namespace psirts
