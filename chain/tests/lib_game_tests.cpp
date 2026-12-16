#include "fixture.hpp"
#include "lib_game.hpp"

#include <fstream>
#include <iterator>

namespace psirts
{
namespace
{

/* The game's own library on files of real matches (tests/data, written by crates/capi/tests/chain_files.rs):
   eight turns on one of the game's maps, honest and with a hacked client in the second seat that mints money
   at turn 3.  */
Bytes
File (const std::string& name)
{
  std::ifstream file (std::string (PSIRTS_TEST_DATA) + "/" + name, std::ios::binary);
  EXPECT_TRUE (file.good ()) << name;
  return Bytes (std::istreambuf_iterator<char> (file), std::istreambuf_iterator<char> ());
}

TEST (LibGameTests, RealGreetingsMakeAMatch)
{
  const LibGame game;
  const Bytes hello0 = File ("hello0"), hello1 = File ("hello1");
  ASSERT_EQ (hello0.size (), HELLO_BYTES);
  Bytes id, other;
  ASSERT_TRUE (game.Agree (hello0, hello1, id));
  EXPECT_EQ (id.size (), 32u);
  /* Not the seats changed, not a player with itself, not bytes that are no greeting.  */
  EXPECT_FALSE (game.Agree (hello1, hello0, other));
  EXPECT_FALSE (game.Agree (hello0, hello0, other));
  EXPECT_FALSE (game.Agree (hello0, Bytes (HELLO_BYTES, 0), other));
  EXPECT_FALSE (game.Agree (Bytes (), Bytes (), other));
  /* Other keys make another match.  */
  ASSERT_TRUE (game.Agree (File ("other-hello0"), File ("other-hello1"), other));
  EXPECT_NE (id, other);
}

TEST (LibGameTests, WhatIsShownAndClaimedIsCheckedAgainstTheGreetings)
{
  const LibGame game;
  const Bytes hello0 = File ("hello0"), hello1 = File ("hello1");
  EXPECT_TRUE (game.ShownSigned (hello0, hello1, 0, File ("honest-shown0")));
  EXPECT_TRUE (game.ShownSigned (hello0, hello1, 1, File ("honest-shown1")));
  EXPECT_FALSE (game.ShownSigned (hello0, hello1, 1, File ("honest-shown0")));
  EXPECT_FALSE (game.ShownSigned (hello0, hello1, 0, Bytes ({1, 2, 3})));
  /* A wrong key is signed all the same: it is for the ruling to hold against the player.  */
  EXPECT_TRUE (game.ShownSigned (hello0, hello1, 1, File ("wrong-key-shown1")));
  /* For another match it is not shown at all.  */
  EXPECT_FALSE (game.ShownSigned (File ("other-hello0"), File ("other-hello1"), 0, File ("honest-shown0")));

  EXPECT_TRUE (game.ClaimSigned (hello0, hello1, File ("cheat-claim-false")));
  EXPECT_TRUE (game.ClaimSigned (hello0, hello1, File ("cheat-claim-true")));
  Bytes changed = File ("cheat-claim-false");
  changed.back () ^= 1;
  EXPECT_FALSE (game.ClaimSigned (hello0, hello1, changed));
  EXPECT_FALSE (game.ClaimSigned (File ("other-hello0"), File ("other-hello1"), File ("cheat-claim-false")));
}

TEST (LibGameTests, RulingsAreTheGamesOwn)
{
  const LibGame game;
  const Bytes hello0 = File ("hello0"), hello1 = File ("hello1");

  Ruling ruling = game.Rule (hello0, hello1, File ("honest-shown0"), File ("honest-shown1"), Bytes ());
  EXPECT_EQ (ruling.kind, Ruling::Kind::HONEST);
  EXPECT_EQ (ruling.turns, 8u);
  EXPECT_FALSE (ruling.lost[0] || ruling.lost[1]);

  /* The cheat, by its one false entry; a true entry of its does nothing.  */
  ruling = game.Rule (hello0, hello1, File ("cheat-shown0"), File ("cheat-shown1"), File ("cheat-claim-false"));
  EXPECT_EQ (ruling.kind, Ruling::Kind::CHEAT);
  EXPECT_EQ (ruling.cheat, 1);
  ruling = game.Rule (hello0, hello1, File ("cheat-shown0"), File ("cheat-shown1"), File ("cheat-claim-true"));
  EXPECT_EQ (ruling.kind, Ruling::Kind::HONEST);

  ruling = game.Rule (hello0, hello1, File ("honest-shown0"), File ("wrong-key-shown1"), Bytes ());
  EXPECT_EQ (ruling.kind, Ruling::Kind::CHEAT);
  EXPECT_EQ (ruling.cheat, 1);

  /* What the library refuses is no ruling: one player's shown twice, bytes that are nothing.  */
  ruling = game.Rule (hello0, hello1, File ("honest-shown0"), File ("honest-shown0"), Bytes ());
  EXPECT_EQ (ruling.kind, Ruling::Kind::NONE);
  ruling = game.Rule (hello0, hello1, Bytes ({1}), Bytes (), Bytes ({2}));
  EXPECT_EQ (ruling.kind, Ruling::Kind::NONE);
}

/* The whole of it through the rules, as moves, with the game's own library behind them.  */
class RealDisputeTests : public RulesFixture
{
protected:

  LibGame real;

  RealDisputeTests ()
  {
    game = &real;
  }

  void
  Playing ()
  {
    ASSERT_TRUE (HostWith (10, "alice", 30, File ("hello0")));
    ASSERT_TRUE (Join (11, "bob", 1, 30, File ("hello1")));
  }

};

TEST_F (RealDisputeTests, AMatchIsHostedAndJoinedWithRealGreetings)
{
  ASSERT_TRUE (HostWith (10, "alice", 30, File ("hello0")));
  /* The host's own greeting, and one for another match's settings and keys in the wrong seat.  */
  EXPECT_FALSE (Join (11, "bob", 1, 30, File ("hello0")));
  EXPECT_FALSE (Join (11, "bob", 1, 30, File ("other-hello0")));
  ASSERT_TRUE (Join (11, "bob", 1, 30, File ("hello1")));
  EXPECT_EQ (Number ("SELECT LENGTH (`match_id`) FROM `matches` WHERE `id` = 1"), 32);
  /* The same two greetings are not a second match.  */
  ASSERT_TRUE (HostWith (12, "alice", 5, File ("hello0")));
  EXPECT_FALSE (Join (13, "bob", 2, 5, File ("hello1")));
}

TEST_F (RealDisputeTests, TheHackedClientLosesItsStake)
{
  Playing ();
  /* Bob's machine minted money at turn 3.  Bob says he won; alice disputes.  */
  ASSERT_TRUE (Say (90, "bob", 1, 8, 1, 0));
  ASSERT_TRUE (Dispute (100, "alice", 1));
  ASSERT_TRUE (Show (110, "alice", 1, File ("cheat-shown0")));
  /* Bob cannot show for alice's seat, or what alice showed.  */
  EXPECT_FALSE (Show (111, "bob", 1, File ("cheat-shown0")));
  ASSERT_TRUE (Show (120, "bob", 1, File ("cheat-shown1")));
  /* A changed entry is not kept; the true one and the false one are.  */
  Bytes changed = File ("cheat-claim-false");
  changed[50] ^= 1;
  EXPECT_FALSE (Claim (121, "alice", 1, changed));
  ASSERT_TRUE (Claim (121, "alice", 1, File ("cheat-claim-true")));
  ASSERT_TRUE (Claim (122, "alice", 1, File ("cheat-claim-false")));
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::FRAUD));
  EXPECT_EQ (OfMatch (1, "loser"), 1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS + 30);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS - 30);
  EXPECT_EQ (OfName ("bob", "frauds"), 1);
}

TEST_F (RealDisputeTests, AnHonestPlayerDisputedLosesNothing)
{
  Playing ();
  /* Bob disputes an honest game and holds up a true entry of his own machine's, which shows nothing.  The
     game had no loser after eight turns, so it is void.  */
  ASSERT_TRUE (Dispute (100, "bob", 1));
  ASSERT_TRUE (Show (110, "alice", 1, File ("honest-shown0")));
  ASSERT_TRUE (Show (120, "bob", 1, File ("honest-shown1")));
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::VOID));
  EXPECT_EQ (Points ("alice"), STARTING_POINTS);
  EXPECT_EQ (Points ("bob"), STARTING_POINTS);
  EXPECT_EQ (OfName ("alice", "frauds"), 0);
}

TEST_F (RealDisputeTests, AWrongKeyLosesTheStake)
{
  Playing ();
  ASSERT_TRUE (Dispute (100, "alice", 1));
  ASSERT_TRUE (Show (110, "alice", 1, File ("honest-shown0")));
  ASSERT_TRUE (Show (120, "bob", 1, File ("wrong-key-shown1")));
  TheRules ().EndBlock (120 + CLAIM_BLOCKS);
  EXPECT_EQ (OfMatch (1, "outcome"), static_cast<int> (Outcome::FRAUD));
  EXPECT_EQ (OfMatch (1, "loser"), 1);
  EXPECT_EQ (Points ("alice"), STARTING_POINTS + 30);
}

} // anonymous namespace
} // namespace psirts
