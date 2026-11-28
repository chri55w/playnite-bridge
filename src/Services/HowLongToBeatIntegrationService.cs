namespace PlayniteBridge.Services
{
    using System;
    using System.Collections;
    using System.Collections.Generic;
    using System.IO;
    using System.Web.Script.Serialization;

    /// <summary>
    /// Reads the local cache written by Lacro59's HowLongToBeat Playnite extension.
    /// It deliberately never contacts HowLongToBeat itself.
    /// </summary>
    internal class HowLongToBeatIntegrationService
    {
        private const string ExtensionId = "e08cd51f-9c9a-4ee3-a094-fde03b55492f";
        private readonly string _directory;
        private readonly string _path;
        private DateTime _loadedAt = DateTime.MinValue;
        private Dictionary<string, object> _byGameId = new Dictionary<string, object>();

        public HowLongToBeatIntegrationService(string extensionsDataPath)
        {
            _directory = Path.Combine(extensionsDataPath, ExtensionId);
            _path = Path.Combine(_directory, "HowLongToBeat.json");
        }

        public bool ChangedSince(DateTime? since)
        {
            var path = CachePath();
            return path != null && (since == null || File.GetLastWriteTimeUtc(path) > since.Value);
        }

        public object Get(Guid gameId)
        {
            Load();
            object value;
            return _byGameId.TryGetValue(gameId.ToString(), out value) ? value : null;
        }

        internal object Parse(string json, Guid gameId)
        {
            var root = new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.DeserializeObject(json);
            var matches = new Dictionary<string, Dictionary<string, object>>();
            FindGameEntries(root, matches);
            Dictionary<string, object> entry;
            if (!matches.TryGetValue(gameId.ToString(), out entry)) return null;
            var items = entry.ContainsKey("Items") ? entry["Items"] as IList : null;
            var item = items != null && items.Count > 0 ? items[0] as Dictionary<string, object> : null;
            var data = item != null && item.ContainsKey("GameHltbData") ? item["GameHltbData"] as Dictionary<string, object> : null;
            if (data == null) return null;
            var main = Seconds(data, "MainStoryClassic", "MainStoryAverage", "MainStoryMedian");
            var extra = Seconds(data, "MainExtraClassic", "MainExtraAverage", "MainExtraMedian");
            var completionist = Seconds(data, "CompletionistClassic", "CompletionistAverage", "CompletionistMedian");
            if (main == 0 && extra == 0 && completionist == 0) return null;
            return new {
                mainStory = main,
                mainExtra = extra,
                completionist,
                url = item.ContainsKey("Url") ? item["Url"] as string : null
            };
        }

        private void Load()
        {
            var path = CachePath();
            if (path == null) { _byGameId.Clear(); return; }
            var changed = File.GetLastWriteTimeUtc(path);
            if (changed <= _loadedAt) return;
            try
            {
                var root = new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.DeserializeObject(File.ReadAllText(path));
                var found = new Dictionary<string, Dictionary<string, object>>();
                FindGameEntries(root, found);
                _byGameId = new Dictionary<string, object>();
                foreach (var pair in found)
                {
                    var json = new JavaScriptSerializer().Serialize(pair.Value);
                    var parsed = Parse(json, Guid.Parse(pair.Key));
                    if (parsed != null) _byGameId[pair.Key] = parsed;
                }
                _loadedAt = changed;
            }
            catch { _byGameId.Clear(); }
        }

        private string CachePath()
        {
            if (File.Exists(_path)) return _path;
            if (!Directory.Exists(_directory)) return null;
            try
            {
                foreach (var candidate in Directory.GetFiles(_directory, "*.json"))
                {
                    if (Path.GetFileName(candidate).IndexOf("HowLongToBeat", StringComparison.OrdinalIgnoreCase) >= 0)
                        return candidate;
                }
            }
            catch { }
            return null;
        }

        private static void FindGameEntries(object value, IDictionary<string, Dictionary<string, object>> found)
        {
            var dict = value as Dictionary<string, object>;
            if (dict != null)
            {
                object id;
                if (dict.TryGetValue("Id", out id) && id != null && dict.ContainsKey("Items"))
                {
                    Guid parsed;
                    if (Guid.TryParse(id.ToString(), out parsed)) found[parsed.ToString()] = dict;
                }
                foreach (var child in dict.Values) FindGameEntries(child, found);
                return;
            }
            var list = value as IEnumerable;
            if (list != null && !(value is string)) foreach (var child in list) FindGameEntries(child, found);
        }

        private static long Seconds(Dictionary<string, object> data, params string[] names)
        {
            foreach (var name in names)
            {
                object value;
                if (data.TryGetValue(name, out value) && value != null)
                {
                    long seconds;
                    if (long.TryParse(value.ToString(), out seconds) && seconds > 0) return seconds;
                }
            }
            return 0;
        }
    }
}
