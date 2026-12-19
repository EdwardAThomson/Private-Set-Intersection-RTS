#include "blocks.hpp"
#include "fixture.hpp"

namespace psirts
{
namespace
{

/* Blocks as the framework hands them over, and the state a client reads back.  */
class BlocksTests : public RulesFixture
{
protected:

  Json::Value moves = Json::Value (Json::arrayValue);

  void
  Add (const std::string& name, const Json::Value& mv)
  {
    Json::Value entry (Json::objectValue);
    entry["name"] = name;
    entry["move"] = mv;
    entry["txid"] = "a transaction";
    moves.append (entry);
  }

  /* Processes the moves added since the last block as the block at `height`.  */
  void
  Block (uint64_t height)
  {
    Json::Value data (Json::objectValue);
    data["block"]["height"] = static_cast<Json::UInt64> (height);
    data["block"]["hash"] = "a hash";
    data["moves"] = moves;
    ProcessBlock (db, *game, data);
    moves = Json::Value (Json::arrayValue);
  }

  static Json::Value
  HostMove (int64_t stake, uint8_t key = 7)
  {
    Json::Value mv (Json::objectValue);
    mv["h"]["g"] = EncodeBase64 (Greeting (0, 1, key));
    mv["h"]["s"] = static_cast<Json::Int64> (stake);
    return mv;
  }

  static Json::Value
  JoinMove (int64_t match, int64_t stake, uint8_t key = 9)
  {
    Json::Value mv (Json::objectValue);
    mv["j"]["m"] = static_cast<Json::Int64> (match);
    mv["j"]["g"] = EncodeBase64 (Greeting (1, 1, key));
    mv["j"]["s"] = static_cast<Json::Int64> (stake);
    return mv;
  }

  static Json::Value
  ResultMove (int64_t match, int turns, int lost0, int lost1)
  {
    Json::Value mv (Json::objectValue);
    mv["r"]["m"] = static_cast<Json::Int64> (match);
    mv["r"]["t"] = turns;
    mv["r"]["l"].append (lost0);
    mv["r"]["l"].append (lost1);
    return mv;
  }

};

TEST_F (BlocksTests, MovesAreTakenInTheBlocksOrder)
{
  /* Hosted and joined in one block: the join comes after the host, so it finds the match.  */
  Add ("alice", HostMove (30));
  Add ("bob", JoinMove (1, 30));
  Block (10);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);
  EXPECT_EQ (OfMatch (1, "joined"), 10);

  /* The other way round the join finds nothing, and the match stays open.  */
  Add ("dave", JoinMove (2, 5, 4));
  Add ("carol", HostMove (5, 3));
  Block (11);
  EXPECT_EQ (OfMatch (2, "state"), OPEN);
  EXPECT_EQ (Points ("dave"), STARTING_POINTS);
}

TEST_F (BlocksTests, WhatIsNotAMoveStopsNothing)
{
  Add ("alice", Json::Value ("words"));
  Add ("alice", Json::Value (Json::arrayValue));
  Add ("alice", HostMove (30));
  Json::Value nameless (Json::objectValue);
  nameless["move"] = HostMove (5);
  moves.append (nameless);
  moves.append (Json::Value (7));
  Block (10);
  EXPECT_EQ (Number ("SELECT COUNT(*) FROM `matches`"), 1);

  /* A block with no moves at all, and one that is not a block.  */
  Json::Value empty (Json::objectValue);
  empty["block"]["height"] = 11;
  ProcessBlock (db, *game, empty);
  ProcessBlock (db, *game, Json::Value ());
  EXPECT_EQ (OfMatch (1, "state"), OPEN);
}

TEST_F (BlocksTests, TheTimeLimitsComeAfterTheBlocksMoves)
{
  Add ("alice", HostMove (30));
  Block (10);
  /* Joined in the very block the match would have closed in.  */
  Add ("bob", JoinMove (1, 30));
  Block (10 + JOIN_BLOCKS);
  EXPECT_EQ (OfMatch (1, "state"), PLAYING);

  Add ("carol", HostMove (5, 3));
  Block (20);
  Block (20 + JOIN_BLOCKS);
  EXPECT_EQ (OfMatch (2, "state"), CLOSED);
  EXPECT_EQ (Points ("carol"), STARTING_POINTS);
}

TEST_F (BlocksTests, TheStateAsAClientReadsIt)
{
  Json::Value state = StateJson (db);
  EXPECT_EQ (state["names"].size (), 0u);
  EXPECT_EQ (state["matches"].size (), 0u);

  Add ("bob", HostMove (30));
  Add ("alice", JoinMove (1, 30));
  Add ("carol", HostMove (5, 3));
  Block (10);
  Add ("alice", ResultMove (1, 1200, 1, 0));
  Block (500);

  state = StateJson (db);
  ASSERT_EQ (state["names"].size (), 3u);
  /* In the order of their names, not of their first moves.  */
  EXPECT_EQ (state["names"][0]["name"].asString (), "alice");
  EXPECT_EQ (state["names"][0]["points"].asInt64 (), STARTING_POINTS - 30);
  EXPECT_EQ (state["names"][2]["name"].asString (), "carol");

  ASSERT_EQ (state["matches"].size (), 2u);
  const Json::Value& playing = state["matches"][0];
  EXPECT_EQ (playing["id"].asInt64 (), 1);
  EXPECT_EQ (playing["state"].asString (), "playing");
  EXPECT_TRUE (playing["outcome"].isNull ());
  EXPECT_EQ (playing["host"].asString (), "bob");
  EXPECT_EQ (playing["guest"].asString (), "alice");
  EXPECT_EQ (playing["stake"].asInt64 (), 30);
  EXPECT_EQ (playing["greetings"][0].asString (), EncodeBase64 (Greeting (0, 1, 7)));
  EXPECT_EQ (playing["greetings"][1].asString (), EncodeBase64 (Greeting (1, 1, 9)));
  /* 32 bytes in hex: the stand-in names a match by the host's key 31 times and then the guest's.  */
  std::string id;
  for (int i = 0; i < 31; ++i)
    id += "07";
  EXPECT_EQ (playing["matchid"].asString (), id + "09");
  EXPECT_EQ (playing["joined"].asInt64 (), 10);
  EXPECT_FALSE (playing["said"][0].asBool ());
  EXPECT_TRUE (playing["said"][1].asBool ());
  EXPECT_TRUE (playing["loser"].isNull ());

  const Json::Value& open = state["matches"][1];
  EXPECT_EQ (open["state"].asString (), "open");
  EXPECT_TRUE (open["guest"].isNull ());
  EXPECT_TRUE (open["greetings"][1].isNull ());
  EXPECT_TRUE (open["matchid"].isNull ());

  /* Agreed, and the words for an ending.  */
  Add ("bob", ResultMove (1, 1200, 1, 0));
  Block (501);
  state = StateJson (db);
  EXPECT_EQ (state["matches"][0]["state"].asString (), "closed");
  EXPECT_EQ (state["matches"][0]["outcome"].asString (), "agreed");
  EXPECT_EQ (state["matches"][0]["loser"].asInt64 (), 0);
  EXPECT_EQ (state["matches"][0]["turns"].asInt64 (), 1200);
  EXPECT_EQ (state["matches"][0]["closed"].asInt64 (), 501);
  EXPECT_EQ (state["names"][0]["won"].asInt64 (), 1);
  EXPECT_EQ (state["names"][1]["lost"].asInt64 (), 1);
}

TEST_F (BlocksTests, ADisputeInTheState)
{
  Add ("alice", HostMove (30));
  Add ("bob", JoinMove (1, 30));
  Block (10);
  Json::Value dispute (Json::objectValue);
  dispute["d"]["m"] = 1;
  Add ("alice", dispute);
  Json::Value show (Json::objectValue);
  show["s"]["m"] = 1;
  show["s"]["x"] = EncodeBase64 (Bytes ({0, 7, 50, 0, 1}));
  Add ("alice", show);
  Block (100);
  Json::Value state = StateJson (db);
  EXPECT_EQ (state["matches"][0]["state"].asString (), "disputed");
  EXPECT_EQ (state["matches"][0]["disputed"].asInt64 (), 100);
  EXPECT_TRUE (state["matches"][0]["shown"][0].asBool ());
  EXPECT_FALSE (state["matches"][0]["shown"][1].asBool ());
  EXPECT_EQ (state["matches"][0]["claims"].asInt64 (), 0);
  /* What alice showed can be read while the dispute is open, and no longer once it is closed.  */
  EXPECT_EQ (state["matches"][0]["showing"][0].asString (), EncodeBase64 (Bytes ({0, 7, 50, 0, 1})));
  EXPECT_TRUE (state["matches"][0]["showing"][1].isNull ());

  /* Bob never shows: the block at the limit ends it.  */
  Block (100 + SHOW_BLOCKS);
  state = StateJson (db);
  EXPECT_EQ (state["matches"][0]["outcome"].asString (), "notshown");
  EXPECT_TRUE (state["matches"][0]["shown"][0].asBool ());
  EXPECT_TRUE (state["matches"][0]["showing"][0].isNull ());
  EXPECT_EQ (state["matches"][0]["loser"].asInt64 (), 1);
}

} // anonymous namespace
} // namespace psirts
