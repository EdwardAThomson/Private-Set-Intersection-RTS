#include "schema.hpp"

#include <gtest/gtest.h>

#include <set>
#include <string>

namespace psirts
{
namespace
{

class SchemaTests : public testing::Test
{
protected:

  sqlite3* db = nullptr;

  SchemaTests ()
  {
    EXPECT_EQ (sqlite3_open (":memory:", &db), SQLITE_OK);
  }

  ~SchemaTests ()
  {
    sqlite3_close (db);
  }

  bool
  Run (const char* sql)
  {
    return sqlite3_exec (db, sql, nullptr, nullptr, nullptr) == SQLITE_OK;
  }

  std::set<std::string>
  Tables ()
  {
    std::set<std::string> names;
    sqlite3_stmt* stmt;
    sqlite3_prepare_v2 (db, "SELECT `name` FROM `sqlite_master` WHERE `type` = 'table'", -1, &stmt, nullptr);
    while (sqlite3_step (stmt) == SQLITE_ROW)
      names.insert (reinterpret_cast<const char*> (sqlite3_column_text (stmt, 0)));
    sqlite3_finalize (stmt);
    return names;
  }

};

TEST_F (SchemaTests, SetsTheTablesUpAndCanBeRunAgain)
{
  ASSERT_TRUE (SetupSchema (db));
  const std::set<std::string> expected = {"names", "matches", "claims", "meta"};
  EXPECT_EQ (Tables (), expected);

  ASSERT_TRUE (Run ("INSERT INTO `names` (`name`, `points`) VALUES ('alice', 100)"));
  ASSERT_TRUE (SetupSchema (db));
  EXPECT_EQ (Tables (), expected);
  /* What was there is still there.  */
  EXPECT_FALSE (Run ("INSERT INTO `names` (`name`, `points`) VALUES ('alice', 100)"));
}

TEST_F (SchemaTests, AMatchAsItIsHostedThenJoined)
{
  ASSERT_TRUE (SetupSchema (db));
  ASSERT_TRUE (Run ("INSERT INTO `matches` (`id`, `state`, `host`, `greeting_host`, `stake_host`, `hosted`)"
                    " VALUES (1, 0, 'alice', x'00', 10, 500)"));
  ASSERT_TRUE (Run ("UPDATE `matches` SET `state` = 1, `guest` = 'bob', `greeting_guest` = x'01',"
                    " `stake_guest` = 10, `match_id` = x'aa', `joined` = 503 WHERE `id` = 1"));
  /* A match needs its host, and a number is one match.  */
  EXPECT_FALSE (Run ("INSERT INTO `matches` (`id`, `state`, `greeting_host`, `stake_host`, `hosted`)"
                     " VALUES (2, 0, x'00', 10, 500)"));
  EXPECT_FALSE (Run ("INSERT INTO `matches` (`id`, `state`, `host`, `greeting_host`, `stake_host`, `hosted`)"
                     " VALUES (1, 0, 'carol', x'00', 10, 500)"));
  /* Claims are kept in the order they came, one to a place.  */
  ASSERT_TRUE (Run ("INSERT INTO `claims` (`match`, `seq`, `by`, `claim`) VALUES (1, 0, 0, x'00')"));
  EXPECT_FALSE (Run ("INSERT INTO `claims` (`match`, `seq`, `by`, `claim`) VALUES (1, 0, 1, x'01')"));
}

} // anonymous namespace
} // namespace psirts
