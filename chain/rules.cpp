#include "rules.hpp"

#include <cstdlib>
#include <variant>
#include <vector>

namespace psirts
{

namespace
{

/* One SQL statement, bound by position and stepped.  A statement that SQLite refuses is a fault in this
   program and not something a move can cause, so it stops the program rather than leave nodes disagreeing.  */
class Statement
{
public:

  Statement (sqlite3* db, const char* sql)
  {
    if (sqlite3_prepare_v2 (db, sql, -1, &stmt, nullptr) != SQLITE_OK)
      std::abort ();
  }

  ~Statement ()
  {
    sqlite3_finalize (stmt);
  }

  Statement (const Statement&) = delete;
  void operator= (const Statement&) = delete;

  Statement&
  Int (int64_t value)
  {
    sqlite3_bind_int64 (stmt, ++bound, value);
    return *this;
  }

  Statement&
  Text (const std::string& value)
  {
    sqlite3_bind_text (stmt, ++bound, value.data (), static_cast<int> (value.size ()), SQLITE_TRANSIENT);
    return *this;
  }

  Statement&
  Blob (const Bytes& value)
  {
    /* A pointer is needed even for no bytes, or SQLite binds NULL.  */
    sqlite3_bind_blob (stmt, ++bound, value.empty () ? "" : reinterpret_cast<const char*> (value.data ()),
                       static_cast<int> (value.size ()), SQLITE_TRANSIENT);
    return *this;
  }

  /* True while there is a row.  */
  bool
  Step ()
  {
    const int rc = sqlite3_step (stmt);
    if (rc != SQLITE_ROW && rc != SQLITE_DONE)
      std::abort ();
    return rc == SQLITE_ROW;
  }

  void
  Run ()
  {
    Step ();
  }

  bool
  IsNull (int column)
  {
    return sqlite3_column_type (stmt, column) == SQLITE_NULL;
  }

  int64_t
  GetInt (int column)
  {
    return sqlite3_column_int64 (stmt, column);
  }

  std::string
  GetText (int column)
  {
    const unsigned char* text = sqlite3_column_text (stmt, column);
    return text == nullptr ? std::string () : std::string (reinterpret_cast<const char*> (text));
  }

  Bytes
  GetBlob (int column)
  {
    const auto* data = static_cast<const uint8_t*> (sqlite3_column_blob (stmt, column));
    const int length = sqlite3_column_bytes (stmt, column);
    return data == nullptr ? Bytes () : Bytes (data, data + length);
  }

private:

  sqlite3_stmt* stmt = nullptr;
  int bound = 0;

};

} // anonymous namespace

Rules::Rules (sqlite3* d, const Game& g) : db (d), game (g) {}

int64_t
Rules::Points (const std::string& name)
{
  Statement get (db, "SELECT `points` FROM `names` WHERE `name` = ?1");
  get.Text (name);
  return get.Step () ? get.GetInt (0) : STARTING_POINTS;
}

void
Rules::AddPoints (const std::string& name, int64_t points)
{
  Statement (db, "INSERT OR IGNORE INTO `names` (`name`, `points`) VALUES (?1, ?2)")
      .Text (name).Int (STARTING_POINTS).Run ();
  Statement (db, "UPDATE `names` SET `points` = `points` + ?2 WHERE `name` = ?1")
      .Text (name).Int (points).Run ();
}

void
Rules::Count (const std::string& name, const char* column)
{
  /* `column` is one of this file's own words, never a move's.  */
  AddPoints (name, 0);
  const std::string sql
      = std::string ("UPDATE `names` SET `") + column + "` = `" + column + "` + 1 WHERE `name` = ?1";
  Statement (db, sql.c_str ()).Text (name).Run ();
}

void
Rules::Close (int64_t id, int64_t height, Outcome outcome)
{
  Statement (db, "UPDATE `matches` SET `state` = ?2, `outcome` = ?3, `closed` = ?4 WHERE `id` = ?1")
      .Int (id).Int (static_cast<int> (MatchState::CLOSED)).Int (static_cast<int> (outcome)).Int (height)
      .Run ();
}

bool
Rules::Move (int64_t height, const std::string& name, const Json::Value& mv)
{
  const auto parsed = ParseMove (mv);
  if (!parsed)
    return false;
  if (const auto* host = std::get_if<HostMove> (&*parsed))
    return Host (height, name, *host);
  if (const auto* join = std::get_if<JoinMove> (&*parsed))
    return Join (height, name, *join);
  if (const auto* result = std::get_if<ResultMove> (&*parsed))
    return Result (height, name, *result);
  if (const auto* dispute = std::get_if<DisputeMove> (&*parsed))
    return Dispute (height, name, *dispute);
  if (const auto* show = std::get_if<ShowMove> (&*parsed))
    return Show (height, name, *show);
  if (const auto* claim = std::get_if<ClaimMove> (&*parsed))
    return Claim (name, *claim);
  return false;
}

bool
Rules::Host (int64_t height, const std::string& name, const HostMove& mv)
{
  if (Points (name) < mv.stake)
    return false;

  Statement (db, "INSERT OR IGNORE INTO `meta` (`key`, `value`) VALUES ('next_match', 1)").Run ();
  Statement next (db, "SELECT `value` FROM `meta` WHERE `key` = 'next_match'");
  next.Step ();
  const int64_t id = next.GetInt (0);
  Statement (db, "UPDATE `meta` SET `value` = ?1 WHERE `key` = 'next_match'").Int (id + 1).Run ();

  AddPoints (name, -mv.stake);
  Statement (db, "INSERT INTO `matches` (`id`, `state`, `host`, `greeting_host`, `stake_host`, `hosted`)"
                 " VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
      .Int (id).Int (static_cast<int> (MatchState::OPEN)).Text (name).Blob (mv.greeting).Int (mv.stake)
      .Int (height).Run ();
  return true;
}

bool
Rules::Join (int64_t height, const std::string& name, const JoinMove& mv)
{
  Statement get (db, "SELECT `state`, `host`, `greeting_host`, `stake_host` FROM `matches` WHERE `id` = ?1");
  get.Int (mv.match);
  if (!get.Step ())
    return false;
  if (get.GetInt (0) != static_cast<int> (MatchState::OPEN))
    return false;
  /* A name does not play itself for points.  */
  if (get.GetText (1) == name)
    return false;
  /* Both stake the same, and the joiner says the number so that it is not surprised by it.  */
  if (get.GetInt (3) != mv.stake || Points (name) < mv.stake)
    return false;

  Bytes matchId;
  if (!game.Agree (get.GetBlob (2), mv.greeting, matchId))
    return false;
  /* The same two greetings again would be a match in which the first one's signatures hold.  */
  Statement used (db, "SELECT COUNT(*) FROM `matches` WHERE `match_id` = ?1");
  used.Blob (matchId);
  used.Step ();
  if (used.GetInt (0) != 0)
    return false;

  AddPoints (name, -mv.stake);
  Statement (db, "UPDATE `matches` SET `state` = ?2, `guest` = ?3, `greeting_guest` = ?4, `stake_guest` = ?5,"
                 " `match_id` = ?6, `joined` = ?7 WHERE `id` = ?1")
      .Int (mv.match).Int (static_cast<int> (MatchState::PLAYING)).Text (name).Blob (mv.greeting)
      .Int (mv.stake).Blob (matchId).Int (height).Run ();
  return true;
}

bool
Rules::Result (int64_t height, const std::string& name, const ResultMove& mv)
{
  Statement get (db, "SELECT `state`, `host`, `guest`, `said_host`, `said_guest`, `said` FROM `matches`"
                     " WHERE `id` = ?1");
  get.Int (mv.match);
  if (!get.Step ())
    return false;
  if (get.GetInt (0) != static_cast<int> (MatchState::PLAYING))
    return false;
  const bool host = get.GetText (1) == name;
  const bool guest = get.GetText (2) == name;
  if (!host && !guest)
    return false;
  /* A player says it once.  If it was wrong, the other will not agree and a dispute decides.  */
  if (get.GetInt (host ? 3 : 4) != 0)
    return false;
  const bool first = get.IsNull (5);

  Statement (db, host ? "UPDATE `matches` SET `said_host` = 1, `turns_host` = ?2, `lost0_host` = ?3,"
                        " `lost1_host` = ?4 WHERE `id` = ?1"
                      : "UPDATE `matches` SET `said_guest` = 1, `turns_guest` = ?2, `lost0_guest` = ?3,"
                        " `lost1_guest` = ?4 WHERE `id` = ?1")
      .Int (mv.match).Int (mv.turns).Int (mv.lost[0] ? 1 : 0).Int (mv.lost[1] ? 1 : 0).Run ();
  if (first)
    Statement (db, "UPDATE `matches` SET `said` = ?2 WHERE `id` = ?1").Int (mv.match).Int (height).Run ();

  Settle (mv.match, height);
  return true;
}

/* Pays a match out if both players have said the same of it.  */
void
Rules::Settle (int64_t id, int64_t height)
{
  Statement get (db, "SELECT `host`, `guest`, `stake_host`, `stake_guest`, `turns_host`, `lost0_host`,"
                     " `lost1_host`, `turns_guest`, `lost0_guest`, `lost1_guest` FROM `matches`"
                     " WHERE `id` = ?1 AND `said_host` = 1 AND `said_guest` = 1");
  get.Int (id);
  if (!get.Step ())
    return;
  if (get.GetInt (4) != get.GetInt (7) || get.GetInt (5) != get.GetInt (8) || get.GetInt (6) != get.GetInt (9))
    return;

  const bool lost[2] = {get.GetInt (5) != 0, get.GetInt (6) != 0};
  Pay (id, height, lost, get.GetInt (4), Outcome::AGREED);
}

/* Ends a match that was played honestly for `turns`, by who had lost: the winner takes both stakes, a draw
   gives them back, and a game nobody had lost is not one to pay on.  */
void
Rules::Pay (int64_t id, int64_t height, const bool lost[2], int64_t turns, Outcome outcome)
{
  if (!lost[0] && !lost[1])
    {
      Void (id, height);
      return;
    }

  Statement get (db, "SELECT `host`, `guest`, `stake_host`, `stake_guest` FROM `matches` WHERE `id` = ?1");
  get.Int (id);
  if (!get.Step ())
    return;
  const std::string names[2] = {get.GetText (0), get.GetText (1)};
  const int64_t stakes[2] = {get.GetInt (2), get.GetInt (3)};

  if (lost[0] && lost[1])
    {
      for (int seat = 0; seat < 2; ++seat)
        {
          AddPoints (names[seat], stakes[seat]);
          Count (names[seat], "drawn");
        }
    }
  else
    {
      const int loser = lost[0] ? 0 : 1;
      AddPoints (names[1 - loser], stakes[0] + stakes[1]);
      Count (names[1 - loser], "won");
      Count (names[loser], "lost");
      Statement (db, "UPDATE `matches` SET `loser` = ?2 WHERE `id` = ?1").Int (id).Int (loser).Run ();
    }
  Statement (db, "UPDATE `matches` SET `turns` = ?2 WHERE `id` = ?1").Int (id).Int (turns).Run ();
  Close (id, height, outcome);
}

/* Ends a match against the player in `seat`, who cheated or did not show: the other takes both stakes.  */
void
Rules::Forfeit (int64_t id, int64_t height, int seat, Outcome outcome)
{
  Statement get (db, "SELECT `host`, `guest`, `stake_host`, `stake_guest` FROM `matches` WHERE `id` = ?1");
  get.Int (id);
  if (!get.Step ())
    return;
  const std::string names[2] = {get.GetText (0), get.GetText (1)};
  AddPoints (names[1 - seat], get.GetInt (2) + get.GetInt (3));
  Count (names[1 - seat], "won");
  Count (names[seat], "lost");
  Count (names[seat], "frauds");
  Statement (db, "UPDATE `matches` SET `loser` = ?2 WHERE `id` = ?1").Int (id).Int (seat).Run ();
  Close (id, height, outcome);
}

bool
Rules::Dispute (int64_t height, const std::string& name, const DisputeMove& mv)
{
  Statement get (db, "SELECT `state`, `host`, `guest` FROM `matches` WHERE `id` = ?1");
  get.Int (mv.match);
  if (!get.Step () || get.GetInt (0) != static_cast<int> (MatchState::PLAYING))
    return false;
  if (get.GetText (1) != name && get.GetText (2) != name)
    return false;
  /* From here the match is over as a game: what the players said of it no longer counts, and both must show.  */
  Statement (db, "UPDATE `matches` SET `state` = ?2, `disputed` = ?3 WHERE `id` = ?1")
      .Int (mv.match).Int (static_cast<int> (MatchState::DISPUTED)).Int (height).Run ();
  return true;
}

bool
Rules::Show (int64_t height, const std::string& name, const ShowMove& mv)
{
  Statement get (db, "SELECT `state`, `host`, `guest`, `greeting_host`, `greeting_guest`,"
                     " `shown_host` IS NOT NULL, `shown_guest` IS NOT NULL FROM `matches` WHERE `id` = ?1");
  get.Int (mv.match);
  if (!get.Step () || get.GetInt (0) != static_cast<int> (MatchState::DISPUTED))
    return false;
  const int seat = get.GetText (1) == name ? 0 : get.GetText (2) == name ? 1 : -1;
  if (seat < 0)
    return false;
  /* A player shows once: what it has shown is what it is held to.  */
  if (get.GetInt (5 + seat) != 0)
    return false;
  if (!game.ShownSigned (get.GetBlob (3), get.GetBlob (4), seat, mv.shown))
    return false;

  Statement (db, seat == 0 ? "UPDATE `matches` SET `shown_host` = ?2 WHERE `id` = ?1"
                           : "UPDATE `matches` SET `shown_guest` = ?2 WHERE `id` = ?1")
      .Int (mv.match).Blob (mv.shown).Run ();
  if (get.GetInt (5 + (1 - seat)) != 0)
    Statement (db, "UPDATE `matches` SET `shown_at` = ?2 WHERE `id` = ?1").Int (mv.match).Int (height).Run ();
  return true;
}

bool
Rules::Claim (const std::string& name, const ClaimMove& mv)
{
  Statement get (db, "SELECT `state`, `host`, `guest`, `greeting_host`, `greeting_guest` FROM `matches`"
                     " WHERE `id` = ?1");
  get.Int (mv.match);
  if (!get.Step () || get.GetInt (0) != static_cast<int> (MatchState::DISPUTED))
    return false;
  const int seat = get.GetText (1) == name ? 0 : get.GetText (2) == name ? 1 : -1;
  if (seat < 0)
    return false;

  Statement count (db, "SELECT COUNT(*) FROM `claims` WHERE `match` = ?1");
  count.Int (mv.match);
  count.Step ();
  const int64_t kept = count.GetInt (0);
  const int64_t more = static_cast<int64_t> (mv.claims.size () / CLAIM_BYTES);
  if (kept + more > MAX_CLAIMS_PER_MATCH)
    return false;

  /* All of a move's claims are kept or none, so that a move does one thing.  */
  const Bytes host = get.GetBlob (3);
  const Bytes guest = get.GetBlob (4);
  std::vector<Bytes> claims;
  for (size_t at = 0; at < mv.claims.size (); at += CLAIM_BYTES)
    {
      claims.emplace_back (mv.claims.begin () + at, mv.claims.begin () + at + CLAIM_BYTES);
      if (!game.ClaimSigned (host, guest, claims.back ()))
        return false;
    }
  for (int64_t i = 0; i < more; ++i)
    Statement (db, "INSERT INTO `claims` (`match`, `seq`, `by`, `claim`) VALUES (?1, ?2, ?3, ?4)")
        .Int (mv.match).Int (kept + i).Int (seat).Blob (claims[i]).Run ();
  return more > 0;
}

/* Rules a dispute in which both have shown, when the time for claims is over.  */
void
Rules::RuleOn (int64_t id, int64_t height)
{
  Bytes claims;
  {
    Statement each (db, "SELECT `claim` FROM `claims` WHERE `match` = ?1 ORDER BY `seq`");
    each.Int (id);
    while (each.Step ())
      {
        const Bytes claim = each.GetBlob (0);
        claims.insert (claims.end (), claim.begin (), claim.end ());
      }
  }
  Statement get (db, "SELECT `greeting_host`, `greeting_guest`, `shown_host`, `shown_guest` FROM `matches`"
                     " WHERE `id` = ?1");
  get.Int (id);
  if (!get.Step ())
    return;
  const Ruling ruling = game.Rule (get.GetBlob (0), get.GetBlob (1), get.GetBlob (2), get.GetBlob (3), claims);

  switch (ruling.kind)
    {
    case Ruling::Kind::HONEST:
      Pay (id, height, ruling.lost, ruling.turns, Outcome::RULED);
      break;
    case Ruling::Kind::CHEAT:
      Forfeit (id, height, ruling.cheat == 0 ? 0 : 1, Outcome::FRAUD);
      break;
    case Ruling::Kind::NONE:
      Void (id, height);
      break;
    }
}

/* Ends a joined match with the stakes returned, and counts it against both.  */
void
Rules::Void (int64_t id, int64_t height)
{
  Statement get (db, "SELECT `host`, `guest`, `stake_host`, `stake_guest` FROM `matches` WHERE `id` = ?1");
  get.Int (id);
  if (!get.Step ())
    return;
  for (int seat = 0; seat < 2; ++seat)
    {
      AddPoints (get.GetText (seat), get.GetInt (2 + seat));
      Count (get.GetText (seat), "unfinished");
    }
  Close (id, height, Outcome::VOID);
}

void
Rules::EndBlock (int64_t height)
{
  /* The numbers are read first and the matches changed after, in the order of their numbers.  */
  std::vector<int64_t> unjoined;
  {
    Statement open (db, "SELECT `id` FROM `matches` WHERE `state` = ?1 AND `hosted` + ?2 <= ?3 ORDER BY `id`");
    open.Int (static_cast<int> (MatchState::OPEN)).Int (JOIN_BLOCKS).Int (height);
    while (open.Step ())
      unjoined.push_back (open.GetInt (0));
  }
  for (const int64_t id : unjoined)
    {
      Statement get (db, "SELECT `host`, `stake_host` FROM `matches` WHERE `id` = ?1");
      get.Int (id);
      get.Step ();
      AddPoints (get.GetText (0), get.GetInt (1));
      Close (id, height, Outcome::UNJOINED);
    }

  std::vector<int64_t> unanswered;
  {
    Statement said (db, "SELECT `id` FROM `matches` WHERE `state` = ?1 AND `said` IS NOT NULL"
                        " AND `said` + ?2 <= ?3 ORDER BY `id`");
    said.Int (static_cast<int> (MatchState::PLAYING)).Int (RESULT_BLOCKS).Int (height);
    while (said.Step ())
      unanswered.push_back (said.GetInt (0));
  }
  for (const int64_t id : unanswered)
    Void (id, height);

  /* Disputes in which not both have shown in time.  */
  std::vector<int64_t> unshown;
  {
    Statement late (db, "SELECT `id` FROM `matches` WHERE `state` = ?1 AND `shown_at` IS NULL"
                        " AND `disputed` + ?2 <= ?3 ORDER BY `id`");
    late.Int (static_cast<int> (MatchState::DISPUTED)).Int (SHOW_BLOCKS).Int (height);
    while (late.Step ())
      unshown.push_back (late.GetInt (0));
  }
  for (const int64_t id : unshown)
    {
      Statement get (db, "SELECT `shown_host` IS NOT NULL, `shown_guest` IS NOT NULL FROM `matches`"
                         " WHERE `id` = ?1");
      get.Int (id);
      get.Step ();
      const bool shown[2] = {get.GetInt (0) != 0, get.GetInt (1) != 0};
      if (!shown[0] && !shown[1])
        Void (id, height);
      else
        Forfeit (id, height, shown[0] ? 1 : 0, Outcome::NOT_SHOWN);
    }

  /* Disputes whose time for claims is over: the game rules.  */
  std::vector<int64_t> ripe;
  {
    Statement due (db, "SELECT `id` FROM `matches` WHERE `state` = ?1 AND `shown_at` IS NOT NULL"
                       " AND `shown_at` + ?2 <= ?3 ORDER BY `id`");
    due.Int (static_cast<int> (MatchState::DISPUTED)).Int (CLAIM_BLOCKS).Int (height);
    while (due.Step ())
      ripe.push_back (due.GetInt (0));
  }
  for (const int64_t id : ripe)
    RuleOn (id, height);
}

} // namespace psirts
