namespace PlayniteBridge.Tests.Services
{
    using System;
    using System.Collections.Generic;
    using System.IO;
    using System.Web.Script.Serialization;
    using NUnit.Framework;
    using PlayniteBridge.Services;

    [TestFixture]
    public class HowLongToBeatIntegrationServiceTests
    {
        [Test]
        public void Parse_ExtractsCachedCommunityTimesForTheMatchingGame()
        {
            var id = Guid.NewGuid();
            var json = @"{
                ""Database"": [{
                    ""Id"": """ + id + @""",
                    ""Items"": [{
                        ""Url"": ""https://howlongtobeat.com/game/123"",
                        ""GameHltbData"": {
                            ""MainStoryClassic"": 14400,
                            ""MainExtraClassic"": 28800,
                            ""CompletionistClassic"": 43200
                        }
                    }]
                }]
            }";

            var result = new HowLongToBeatIntegrationService("dummy").Parse(json, id);
            var serializer = new JavaScriptSerializer();
            var data = serializer.Deserialize<Dictionary<string, object>>(serializer.Serialize(result));

            Assert.AreEqual(14400, data["mainStory"]);
            Assert.AreEqual(28800, data["mainExtra"]);
            Assert.AreEqual(43200, data["completionist"]);
            Assert.AreEqual("https://howlongtobeat.com/game/123", data["url"]);
        }

        [Test]
        public void Get_ReadsThePerGameCacheWrittenByTheCurrentHltbExtension()
        {
            var root = Path.Combine(Path.GetTempPath(), "playnite-bridge-hltb-" + Guid.NewGuid());
            var id = Guid.NewGuid();
            var cache = Path.Combine(root, "e08cd51f-9c9a-4ee3-a094-fde03b55492f", "HowLongToBeat");
            Directory.CreateDirectory(cache);
            try
            {
                File.WriteAllText(Path.Combine(cache, id + ".json"), @"{
                    ""Id"": """ + id + @""",
                    ""Items"": [{
                        ""Url"": ""https://howlongtobeat.com/game?id=123"",
                        ""GameHltbData"": { ""MainStoryClassic"": 14400 }
                    }]
                }");

                var result = new HowLongToBeatIntegrationService(root).Get(id);
                var serializer = new JavaScriptSerializer();
                var data = serializer.Deserialize<Dictionary<string, object>>(serializer.Serialize(result));
                Assert.AreEqual(14400, data["mainStory"]);
            }
            finally
            {
                if (Directory.Exists(root)) Directory.Delete(root, true);
            }
        }

        [Test]
        public void GetCacheFileVersions_ReturnsEachGameIdAndItsFileTimestamp()
        {
            var root = Path.Combine(Path.GetTempPath(), "playnite-bridge-hltb-" + Guid.NewGuid());
            var recentId = Guid.NewGuid();
            var oldId = Guid.NewGuid();
            var cache = Path.Combine(root, "e08cd51f-9c9a-4ee3-a094-fde03b55492f", "HowLongToBeat");
            Directory.CreateDirectory(cache);
            try
            {
                var recent = Path.Combine(cache, recentId + ".json");
                var old = Path.Combine(cache, oldId + ".json");
                File.WriteAllText(recent, "{}");
                File.WriteAllText(old, "{}");
                File.SetLastWriteTimeUtc(old, DateTime.UtcNow.AddHours(-1));

                var versions = new HowLongToBeatIntegrationService(root).GetCacheFileVersions();

                Assert.That(versions.Keys, Does.Contain(recentId));
                Assert.That(versions.Keys, Does.Contain(oldId));
                Assert.That(versions[recentId], Is.EqualTo(File.GetLastWriteTimeUtc(recent).Ticks));
                Assert.That(versions[oldId], Is.EqualTo(File.GetLastWriteTimeUtc(old).Ticks));
            }
            finally
            {
                if (Directory.Exists(root)) Directory.Delete(root, true);
            }
        }
    }
}
