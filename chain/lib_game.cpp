#include "lib_game.hpp"

#include "psi_rts.h"

namespace psirts
{

namespace
{

/* The record with no entries that the library reads a match from, or no bytes if the greetings make none.  */
Bytes
Case (const Bytes& host, const Bytes& guest)
{
  size_t length = 0;
  if (psi_rts_case (host.data (), host.size (), guest.data (), guest.size (), nullptr, 0, &length)
      != PSI_RTS_TOO_SMALL)
    return Bytes ();
  Bytes record (length);
  if (psi_rts_case (host.data (), host.size (), guest.data (), guest.size (), record.data (), record.size (),
                    &length)
      != PSI_RTS_OK)
    return Bytes ();
  record.resize (length);
  return record;
}

} // anonymous namespace

bool
LibGame::Agree (const Bytes& host, const Bytes& guest, Bytes& matchId) const
{
  const Bytes record = Case (host, guest);
  if (record.empty ())
    return false;
  matchId.assign (32, 0);
  return psi_rts_match_id (record.data (), record.size (), matchId.data ()) == PSI_RTS_OK;
}

bool
LibGame::ShownSigned (const Bytes& host, const Bytes& guest, int seat, const Bytes& shown) const
{
  const Bytes record = Case (host, guest);
  if (record.empty () || seat < 0 || seat > 1)
    return false;
  return psi_rts_shown_signed (record.data (), record.size (), shown.data (), shown.size (),
                               static_cast<uint8_t> (seat))
         == 1;
}

bool
LibGame::ClaimSigned (const Bytes& host, const Bytes& guest, const Bytes& claim) const
{
  const Bytes record = Case (host, guest);
  if (record.empty ())
    return false;
  return psi_rts_claim_signed (record.data (), record.size (), claim.data (), claim.size ()) == 1;
}

Ruling
LibGame::Rule (const Bytes& host, const Bytes& guest, const Bytes& shownHost, const Bytes& shownGuest,
               const Bytes& claims) const
{
  Ruling ruling;
  const Bytes record = Case (host, guest);
  if (record.empty ())
    return ruling;

  psi_rts_verdict verdict{};
  if (psi_rts_dispute (record.data (), record.size (), shownHost.data (), shownHost.size (),
                       shownGuest.data (), shownGuest.size (), claims.data (), claims.size (), &verdict)
      != PSI_RTS_OK)
    return ruling;

  switch (verdict.kind)
    {
    case PSI_RTS_HONEST:
      ruling.kind = Ruling::Kind::HONEST;
      ruling.turns = verdict.turn;
      ruling.lost[0] = verdict.lost[0] != 0;
      ruling.lost[1] = verdict.lost[1] != 0;
      break;
    case PSI_RTS_FRAUD:
    case PSI_RTS_WRONG_KEY:
      if (verdict.player <= 1)
        {
          ruling.kind = Ruling::Kind::CHEAT;
          ruling.cheat = verdict.player;
        }
      break;
    default:
      /* No room, or a record the library will not read: nobody is shown to be at fault.  */
      break;
    }
  return ruling;
}

} // namespace psirts
