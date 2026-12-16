#include "logic.hpp"

#include "blocks.hpp"
#include "schema.hpp"

#include <glog/logging.h>

namespace psirts
{

void
Logic::SetGenesisBlock (const unsigned height, const std::string& hashHex)
{
  genesisHeight = height;
  genesisHash = hashHex;
}

void
Logic::SetupSchema (xaya::SQLiteDatabase& db)
{
  db.AccessDatabase ([] (sqlite3* handle)
    {
      CHECK (psirts::SetupSchema (handle)) << "the tables could not be set up";
    });
}

void
Logic::GetInitialStateBlock (unsigned& height, std::string& hashHex) const
{
  height = genesisHeight;
  hashHex = genesisHash;
}

void
Logic::InitialiseState (xaya::SQLiteDatabase&)
{
  /* The game starts with no matches, and every name with the starting points it has until it plays.  */
}

void
Logic::UpdateState (xaya::SQLiteDatabase& db, const Json::Value& blockData)
{
  db.AccessDatabase ([&] (sqlite3* handle)
    {
      ProcessBlock (handle, game, blockData);
    });
}

Json::Value
Logic::GetStateAsJson (const xaya::SQLiteDatabase& db)
{
  return db.ReadDatabase ([] (sqlite3* handle)
    {
      return StateJson (handle);
    });
}

} // namespace psirts
