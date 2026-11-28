namespace PlayniteBridge.Tests.Services
{
    using System;
    using System.Collections.Generic;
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
    }
}
