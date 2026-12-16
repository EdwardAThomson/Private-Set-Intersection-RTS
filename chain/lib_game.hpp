#ifndef PSIRTS_LIB_GAME_HPP
#define PSIRTS_LIB_GAME_HPP

#include "rules.hpp"

namespace psirts
{

/**
 * The game's own answers, from libpsi_rts.a (crates/capi): the Rust code the players' machines run.  It adds
 * no rule of its own.  Whatever the library cannot rule on, or refuses, is "no" or no ruling here.
 */
class LibGame : public Game
{
public:

  bool Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const override;
  bool ShownSigned (const Bytes& host, const Bytes& guest, int seat, const Bytes& shown) const override;
  bool ClaimSigned (const Bytes& host, const Bytes& guest, const Bytes& claim) const override;
  Ruling Rule (const Bytes& host, const Bytes& guest, const Bytes& shownHost, const Bytes& shownGuest,
               const Bytes& claims) const override;

};

} // namespace psirts

#endif
