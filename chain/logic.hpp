#ifndef PSIRTS_LOGIC_HPP
#define PSIRTS_LOGIC_HPP

#include "lib_game.hpp"

#include <xayagame/sqlitegame.hpp>
#include <xayagame/sqlitestorage.hpp>

#include <json/json.h>

#include <string>

namespace psirts
{

/**
 * The game as the Xaya framework runs it: the tables, a block's moves put to the rules, and the state as
 * JSON.  It holds no rule: those are in rules.hpp and the game's own library.  The framework keeps the
 * database, hands blocks over in order and undoes them when the chain reorganises.
 */
class Logic : public xaya::SQLiteGame
{
public:

  Logic () = default;

  Logic (const Logic&) = delete;
  void operator= (const Logic&) = delete;

  /** The block the game starts from.  An empty hash takes whichever block is at that height.  */
  void SetGenesisBlock (unsigned height, const std::string& hashHex);

protected:

  void SetupSchema (xaya::SQLiteDatabase& db) override;
  void GetInitialStateBlock (unsigned& height, std::string& hashHex) const override;
  void InitialiseState (xaya::SQLiteDatabase& db) override;
  void UpdateState (xaya::SQLiteDatabase& db, const Json::Value& blockData) override;
  Json::Value GetStateAsJson (const xaya::SQLiteDatabase& db) override;

private:

  LibGame game;
  unsigned genesisHeight = 0;
  std::string genesisHash;

};

} // namespace psirts

#endif
