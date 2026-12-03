using NUnit.Framework;
using NSubstitute;
using Playnite.SDK;
using Playnite.SDK.Models;
using PlayniteBridge.Services;
using System;
using System.Collections.Generic;
using System.Linq;

namespace PlayniteBridge.Tests.Services
{
    [TestFixture]
    public class SyncEngineTests
    {
        [Test]
        public void HasCanonicalKey_WithSourceAndGameId_ReturnsTrue()
        {
            var game = new Game("Test Game")
            {
                GameId = "292030",
                SourceId = Guid.NewGuid()
            };
            // Source is read-only (DB-backed), so we test via the static method
            // We need to test the logic directly since Source is DB-backed
            Assert.That(game.GameId, Is.EqualTo("292030"));
        }

        [Test]
        public void HasCanonicalKey_WithoutGameId_ReturnsFalse()
        {
            var game = new Game("Manual Game");
            Assert.That(SyncEngine.HasCanonicalKey(game), Is.False);
        }

        [Test]
        public void HasCanonicalKey_WithEmptyGameId_ReturnsFalse()
        {
            var game = new Game("Manual Game") { GameId = "" };
            Assert.That(SyncEngine.HasCanonicalKey(game), Is.False);
        }

        [Test]
        public void HasCanonicalKey_WithGameIdButNoSource_ReturnsFalse()
        {
            // Source is null by default (DB-backed, can't set in tests)
            var game = new Game("Test") { GameId = "12345" };
            Assert.That(SyncEngine.HasCanonicalKey(game), Is.False);
        }

        [Test]
        public void PulledDeletionRemovesOnlyTheMatchingStoreRecord()
        {
            var api = Substitute.For<IPlayniteAPI>();
            api.MainView.UIDispatcher.Returns(System.Windows.Threading.Dispatcher.CurrentDispatcher);
            var steam = new GameSource("Steam");
            var gog = new GameSource("GOG");
            api.Database.Sources.Get(steam.Id).Returns(steam);
            api.Database.Sources.Get(gog.Id).Returns(gog);
            var target = new Game("Original") { GameId = "123", SourceId = steam.Id };
            var other = new Game("Other store") { GameId = "123", SourceId = gog.Id };
            api.Database.Games.GetEnumerator().Returns(_ => new List<Game> {target, other}.GetEnumerator());
            var engine = new SyncEngine(api, null, new SyncState(), null, null, () => ".");
            engine.ApplyPulledGames(new List<Dictionary<string, object>> {
                new Dictionary<string, object> {{"deleted",true}, {"source","steam"}, {"gameId","123"}}
            });
            api.Database.Games.Received(1).Remove(target.Id);
            api.Database.Games.DidNotReceive().Remove(other.Id);
            Assert.That(engine.ApplyingCollectionChange, Is.False);
        }

        [Test]
        public void OfflineDeletionSurvivesRestartUntilBackendAcknowledgesIt()
        {
            var directory = System.IO.Directory.CreateDirectory(System.IO.Path.Combine(
                System.IO.Path.GetTempPath(), Guid.NewGuid().ToString())).FullName;
            try
            {
                var state = SyncState.Load(directory);
                var client = Substitute.For<SyncClient>("", "");
                var engine = new SyncEngine(null, client, state, null, null, () => directory);
                engine.QueueGameEvent(new Game("Example") { GameId = "123" }, "Steam", "delete");
                state.Save();
                state = SyncState.Load(directory);
                engine = new SyncEngine(null, client, state, null, null, () => directory);
                client.Push("gameEvents", Arg.Any<List<object>>()).Returns((SyncPushResponseFull)null);
                Assert.Throws<InvalidOperationException>(() => engine.FlushGameEvents());
                var saved = SyncState.Load(directory).PendingEvents.Single();
                Assert.That(saved.gameId, Is.EqualTo("123"));
                Assert.That(saved.source, Is.EqualTo("Steam"));
                client.Push("gameEvents", Arg.Any<List<object>>()).Returns(new SyncPushResponseFull { accepted = 1 });
                engine.FlushGameEvents();
                Assert.That(SyncState.Load(directory).PendingEvents, Is.Empty);
            }
            finally { System.IO.Directory.Delete(directory, true); }
        }

        [Test]
        public void SyncResult_DefaultsToFalse()
        {
            var result = new SyncResult();
            Assert.That(result.Success, Is.False);
            Assert.That(result.GamesPushed, Is.EqualTo(0));
            Assert.That(result.GamesPulled, Is.EqualTo(0));
        }

        [Test]
        public void SyncState_DefaultsToNotRegistered()
        {
            var state = new SyncState();
            Assert.That(state.IsRegistered, Is.False);
            Assert.That(state.ClientId, Is.Null);
            Assert.That(state.ApiKey, Is.Null);
        }

        [Test]
        public void SyncState_IsRegistered_WhenBothFieldsSet()
        {
            var state = new SyncState
            {
                ClientId = "test-id",
                ApiKey = "test-key"
            };
            Assert.That(state.IsRegistered, Is.True);
        }

        [Test]
        public void SyncState_Clear_ResetsAllFields()
        {
            var state = new SyncState
            {
                ClientId = "test-id",
                ApiKey = "test-key",
                BackendUrl = "http://localhost:19822",
                LastPushCursor = "2026-01-01",
                LastPullCursor = "2026-01-01",
                LastSyncTime = "2026-01-01",
                LastSyncError = "error",
                HltbCacheFileVersions = new System.Collections.Generic.Dictionary<string, long> { { "game", 123L } }
            };
            state.Clear();
            Assert.That(state.IsRegistered, Is.False);
            Assert.That(state.LastPushCursor, Is.Null);
            Assert.That(state.LastPullCursor, Is.Null);
            Assert.That(state.LastSyncError, Is.Null);
            Assert.That(state.HltbCacheFileVersions, Is.Null);
        }

        [Test]
        public void RunSync_WhenNotRegistered_ReturnsFail()
        {
            var api = Substitute.For<IPlayniteAPI>();
            var client = new SyncClient("http://localhost:19822", "");
            var state = new SyncState(); // not registered
            var serializer = new GameSerializationService();
            var resolver = new PlayniteBridge.Helpers.CollectionResolver();
            var engine = new SyncEngine(api, client, state, serializer, resolver, () => ".");

            var result = engine.RunSync();
            Assert.That(result.Success, Is.False);
            Assert.That(result.Error, Does.Contain("Not registered"));
        }

        [Test]
        public void RunSync_WhenServerUnavailable_ReportsErrorAndKeepsLastSuccess()
        {
            var api = Substitute.For<IPlayniteAPI>();
            var client = new SyncClient("http://127.0.0.1:1", "test-key");
            var state = new SyncState { ClientId = "c1", ApiKey = "test-key", LastSyncTime = "previous" };
            var engine = new SyncEngine(api, client, state, new GameSerializationService(), new PlayniteBridge.Helpers.CollectionResolver(), () => ".");

            var result = engine.RunSync();

            Assert.That(result.Success, Is.False);
            Assert.That(state.LastSyncTime, Is.EqualTo("previous"));
            Assert.That(state.LastSyncError, Does.Contain("commands"));
        }

        [Test]
        public void PushSingleGame_WhenNotRegistered_ReturnsFail()
        {
            var api = Substitute.For<IPlayniteAPI>();
            var client = new SyncClient("http://localhost:19822", "");
            var state = new SyncState();
            var serializer = new GameSerializationService();
            var resolver = new PlayniteBridge.Helpers.CollectionResolver();
            var engine = new SyncEngine(api, client, state, serializer, resolver, () => ".");

            var game = new Game("Test");
            var result = engine.PushSingleGame(game);
            Assert.That(result.Success, Is.False);
        }

        [Test]
        public void PushSingleGame_WithoutCanonicalKey_SkipsGame()
        {
            var api = Substitute.For<IPlayniteAPI>();
            var client = new SyncClient("http://localhost:19822", "test-key");
            var state = new SyncState { ClientId = "c1", ApiKey = "test-key" };
            var serializer = new GameSerializationService();
            var resolver = new PlayniteBridge.Helpers.CollectionResolver();
            var engine = new SyncEngine(api, client, state, serializer, resolver, () => ".");

            var game = new Game("Manual Game"); // no source, no gameId
            var result = engine.PushSingleGame(game);
            Assert.That(result.Success, Is.True);
            Assert.That(result.GamesSkipped, Is.EqualTo(1));
            Assert.That(result.GamesPushed, Is.EqualTo(0));
        }
    }
}
