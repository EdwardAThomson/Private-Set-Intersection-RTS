/* psirtsd: the game state processor for psi-rts.  It follows a chain through the Xaya framework and serves the
   game's state.  Everything it decides is in rules.hpp and the game's own library; this is flags and no more.  */
#include "logic.hpp"
#include "moves.hpp"

#include <xayagame/defaultmain.hpp>

#include <gflags/gflags.h>
#include <glog/logging.h>

#include <cstdlib>
#include <iostream>

namespace
{

DEFINE_string (xaya_rpc_url, "", "where the chain's JSON-RPC interface is (Xaya X or Xaya Core)");
DEFINE_int32 (xaya_rpc_protocol, 2, "the JSON-RPC version to speak to it: 2 for Xaya X, 1 for Xaya Core");
DEFINE_bool (xaya_rpc_wait, false, "wait at the start for the chain's interface to come up");
DEFINE_int32 (game_rpc_port, 0, "the port to serve the game's state on (not served if 0)");
DEFINE_bool (game_rpc_listen_locally, true, "serve the game's state to this machine only");
DEFINE_int32 (enable_pruning, -1, "if not negative, keep undo data for only this many blocks");
DEFINE_string (datadir, "", "the folder for the game's database (the game's id and the chain are added)");
DEFINE_uint64 (genesis_height, 0, "the block height the game starts from");
DEFINE_string (genesis_hash, "", "that block's hash in hex (empty takes whichever block is at that height)");

} // anonymous namespace

int
main (int argc, char** argv)
{
  google::InitGoogleLogging (argv[0]);
  gflags::SetUsageMessage ("Run the psi-rts game state processor");
  gflags::SetVersionString ("0.1.0");
  gflags::ParseCommandLineFlags (&argc, &argv, true);

  if (FLAGS_xaya_rpc_url.empty ())
    {
      std::cerr << "Error: --xaya_rpc_url must be set" << std::endl;
      return EXIT_FAILURE;
    }
  if (FLAGS_datadir.empty ())
    {
      std::cerr << "Error: --datadir must be set" << std::endl;
      return EXIT_FAILURE;
    }

  xaya::GameDaemonConfiguration config;
  config.XayaRpcUrl = FLAGS_xaya_rpc_url;
  config.XayaJsonRpcProtocol = FLAGS_xaya_rpc_protocol;
  config.XayaRpcWait = FLAGS_xaya_rpc_wait;
  if (FLAGS_game_rpc_port != 0)
    {
      config.GameRpcServer = xaya::RpcServerType::HTTP;
      config.GameRpcPort = FLAGS_game_rpc_port;
      config.GameRpcListenLocally = FLAGS_game_rpc_listen_locally;
    }
  config.EnablePruning = FLAGS_enable_pruning;
  config.DataDirectory = FLAGS_datadir;
  /* Xaya X reports a lower version than the framework asks of Xaya Core.  */
  if (FLAGS_xaya_rpc_protocol == 2)
    config.MinXayaVersion = 0;

  psirts::Logic logic;
  logic.SetGenesisBlock (FLAGS_genesis_height, FLAGS_genesis_hash);

  return xaya::SQLiteMain (config, psirts::GAME_ID, logic);
}
