using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using System.Linq;
using TecniLauncher.Services;

namespace TecniLauncher
{
    public class ModInfo : System.ComponentModel.INotifyPropertyChanged
    {
        public string title { get; set; }
        public string description { get; set; }
        public string icon_url { get; set; }
        public string project_id { get; set; }
        public string author { get; set; }
        public string slug { get; set; }
        public long downloads { get; set; }
        public bool esRecomendado { get; set; } = false;

        [System.Text.Json.Serialization.JsonIgnore]
        public FuenteContenido Fuente { get; set; } = FuenteContenido.Modrinth;

        private bool _estaInstalado;
        public bool estaInstalado
        {
            get => _estaInstalado;
            set { if (_estaInstalado == value) return; _estaInstalado = value; NotificarEstado(); }
        }

        private bool _instalando;
        public bool instalando
        {
            get => _instalando;
            set { if (_instalando == value) return; _instalando = value; NotificarEstado(); }
        }

        [System.Text.Json.Serialization.JsonIgnore]
        public bool PuedeInstalar => !_estaInstalado && !_instalando;

        // ---- Disponibilidad por plataforma (la búsqueda une Modrinth y CurseForge en una sola tarjeta)
        [System.Text.Json.Serialization.JsonIgnore] public string? IdModrinth { get; set; }
        [System.Text.Json.Serialization.JsonIgnore] public string? SlugModrinth { get; set; }
        [System.Text.Json.Serialization.JsonIgnore] public string? IdCurseForge { get; set; }
        [System.Text.Json.Serialization.JsonIgnore] public string? SlugCurseForge { get; set; }
        [System.Text.Json.Serialization.JsonIgnore] public bool EnModrinth => !string.IsNullOrEmpty(IdModrinth);
        [System.Text.Json.Serialization.JsonIgnore] public bool EnCurseForge => !string.IsNullOrEmpty(IdCurseForge);

        /// <summary>project_id, slug y Fuente pasan a la plataforma preferida si el mod está en las dos.</summary>
        public void AplicarPreferencia(FuenteContenido preferida)
        {
            bool usarCf = EnCurseForge && (preferida == FuenteContenido.CurseForge || !EnModrinth);
            if (usarCf) { project_id = IdCurseForge!; slug = SlugCurseForge ?? ""; Fuente = FuenteContenido.CurseForge; }
            else if (EnModrinth) { project_id = IdModrinth!; slug = SlugModrinth ?? ""; Fuente = FuenteContenido.Modrinth; }
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(EnModrinth)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(EnCurseForge)));
        }

        [System.Text.Json.Serialization.JsonIgnore]
        public string BotonTexto =>
            _instalando ? Core.T("Mods_Instalando") :
            _estaInstalado ? Core.T("Mods_Instalado") :
            Core.T("Mods_Install");

        [System.Text.Json.Serialization.JsonIgnore]
        public string DescargasTexto =>
            downloads >= 1_000_000 ? $"{downloads / 1_000_000.0:0.#}M" :
            downloads >= 1_000 ? $"{downloads / 1_000.0:0.#}K" :
            downloads.ToString();

        public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;
        private void NotificarEstado()
        {
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(estaInstalado)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(instalando)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(PuedeInstalar)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(BotonTexto)));
        }
    }

    public class FiltroItem
    {
        public string Clave { get; set; } = "";
        public string Texto { get; set; } = "";
        public override string ToString() => Texto;
    }

    public enum TipoComplemento { Mod, Textura, Shader }

    public static class TipoComplementoExtensiones
    {
        public static string ProjectType(this TipoComplemento t) => t switch
        {
            TipoComplemento.Textura => "resourcepack",
            TipoComplemento.Shader => "shader",
            _ => "mod"
        };

        public static string Carpeta(this TipoComplemento t) => t switch
        {
            TipoComplemento.Textura => "resourcepacks",
            TipoComplemento.Shader => "shaderpacks",
            _ => "mods"
        };

        public static string[] Extensiones(this TipoComplemento t) =>
            t == TipoComplemento.Mod ? new[] { ".jar" } : new[] { ".zip" };

        public static string Icono(this TipoComplemento t) => t switch
        {
            TipoComplemento.Textura => "🎨",
            TipoComplemento.Shader => "✨",
            _ => "🧩"
        };

        public static bool UsaLoader(this TipoComplemento t) => t == TipoComplemento.Mod;

        public static string[] Categorias(this TipoComplemento t) => t switch
        {
            TipoComplemento.Textura => new[]
            {
                "vanilla-like", "realistic", "simplistic", "themed", "cursed", "decoration", "combat", "tweaks", "utility",
                "16x", "32x", "64x", "128x", "256x", "512x+"
            },
            TipoComplemento.Shader => new[]
            {
                "vanilla-like", "realistic", "semi-realistic", "cartoon", "fantasy", "cursed",
                "atmosphere", "bloom", "colored-lighting", "foliage", "path-tracing", "pbr", "reflections", "shadows"
            },
            _ => new[]
            {
                "adventure", "cursed", "decoration", "economy", "equipment", "food", "game-mechanics",
                "library", "magic", "management", "minigame", "mobs", "optimization", "social",
                "storage", "technology", "transportation", "utility", "worldgen"
            }
        };
    }

    public class ModLocal : System.ComponentModel.INotifyPropertyChanged
    {
        private const string SufijoDeshabilitado = ".disabled";

        public string Icono { get; }

        public string Directorio { get; }
        public string NombreArchivo { get; private set; }
        public long Bytes { get; }
        public bool Habilitado { get; private set; }

        public ModLocal(System.IO.FileInfo f, string icono = "🧩")
        {
            Icono = icono;
            Directorio = f.DirectoryName ?? "";
            NombreArchivo = f.Name;
            Bytes = f.Length;
            Habilitado = !f.Name.EndsWith(SufijoDeshabilitado, StringComparison.OrdinalIgnoreCase);
            ClaveCache = $"{f.FullName}|{f.Length}|{f.LastWriteTimeUtc.Ticks}";
        }

        /// <summary>Clave con la que el launcher cachea a qué proyecto corresponde el archivo.</summary>
        public string ClaveCache { get; }

        // Datos del proyecto en Modrinth/CurseForge (se rellenan en segundo plano).
        public string? NombreReal { get; private set; }
        public string? IconoUrl { get; private set; }
        public bool EnModrinth { get; private set; }
        public bool EnCurseForge { get; private set; }
        public bool TieneIcono => !string.IsNullOrEmpty(IconoUrl);

        public void AplicarInfo(string? nombre, string? icono, FuenteContenido fuente)
        {
            if (!string.IsNullOrWhiteSpace(nombre)) NombreReal = nombre;
            if (!string.IsNullOrWhiteSpace(icono)) IconoUrl = icono;
            if (fuente == FuenteContenido.CurseForge) EnCurseForge = true; else EnModrinth = true;
            foreach (var n in new[] { nameof(NombreReal), nameof(IconoUrl), nameof(TieneIcono), nameof(EnModrinth), nameof(EnCurseForge), nameof(Titulo), nameof(Detalle) })
                PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(n));
        }

        private string NombreSinExtension
        {
            get
            {
                string n = NombreArchivo;
                if (n.EndsWith(SufijoDeshabilitado, StringComparison.OrdinalIgnoreCase)) n = n[..^SufijoDeshabilitado.Length];
                if (n.EndsWith(".jar", StringComparison.OrdinalIgnoreCase) || n.EndsWith(".zip", StringComparison.OrdinalIgnoreCase)) n = n[..^4];
                return n;
            }
        }

        public string RutaCompleta => System.IO.Path.Combine(Directorio, NombreArchivo);

        /// <summary>Nombre del mod si se identificó; si no, el nombre del archivo.</summary>
        public string Titulo => NombreReal ?? NombreSinExtension;

        private string Tamano => Bytes >= 1024 * 1024 ? $"{Bytes / 1048576.0:0.#} MB" : $"{Math.Max(1, Bytes / 1024)} KB";

        /// <summary>Con nombre real: "archivo · tamaño"; si no, solo el tamaño.</summary>
        public string Detalle => NombreReal != null ? $"{NombreSinExtension} · {Tamano}" : Tamano;

        public bool Alternar(out string? error)
        {
            error = null;
            try
            {
                string destinoNombre = Habilitado ? NombreArchivo + SufijoDeshabilitado : NombreArchivo[..^SufijoDeshabilitado.Length];
                string destino = System.IO.Path.Combine(Directorio, destinoNombre);
                if (System.IO.File.Exists(destino))
                {
                    error = Core.T("Msg_ModDuplicado", destinoNombre);
                    Refrescar();
                    return false;
                }
                System.IO.File.Move(RutaCompleta, destino);
                NombreArchivo = destinoNombre;
                Habilitado = !Habilitado;
                Refrescar();
                return true;
            }
            catch (Exception ex)
            {
                error = ex.Message;
                Refrescar();
                return false;
            }
        }

        public void Refrescar()
        {
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(Habilitado)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(NombreArchivo)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(Titulo)));
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(Detalle)));
        }

        public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;
    }

    public class DependenciaMod
    {
        public string? ProjectId { get; set; }
        public string? VersionId { get; set; }
    }

    public class ModVersion
    {
        public string ProjectId { get; set; } = "";
        public string VersionId { get; set; } = "";
        public string NombreVersion { get; set; }
        public string Tipo { get; set; }
        public string Fecha { get; set; }
        public string NombreArchivo { get; set; }
        public string UrlDescarga { get; set; }
        /// <summary>sha1 del archivo principal (solo Modrinth).</summary>
        public string? Sha1 { get; set; }
        /// <summary>
        /// Elige la versión a instalar de una lista ordenada de más nueva a más antigua:
        /// la última estable (release) por defecto, o la última a secas si el usuario lo prefiere.
        /// </summary>
        public static ModVersion? Elegir(IEnumerable<ModVersion> lista) =>
            Core.PreferirUltimaVersion
                ? lista.FirstOrDefault()
                : lista.FirstOrDefault(v => v.Tipo == "release") ?? lista.FirstOrDefault();
        public string ColorTipo => Tipo == "release" ? "#2ecc71" : (Tipo == "beta" ? "#f1c40f" : "#e74c3c");
        public FuenteContenido Fuente { get; set; } = FuenteContenido.Modrinth;
        public bool EsCurseForge => Fuente == FuenteContenido.CurseForge;
        public List<DependenciaMod> Requeridas { get; set; } = new List<DependenciaMod>();
        public List<string> DependenciasRequeridas => Requeridas
            .Where(d => !string.IsNullOrEmpty(d.ProjectId)).Select(d => d.ProjectId!).ToList();
    }

    public class ResultadoDependencias
    {
        public List<ModVersion> Descargas { get; set; } = new List<ModVersion>();
        public List<string> SinVersionCompatible { get; set; } = new List<string>();
    }

    public class ModrinthAPI
    {
        private static readonly HttpClient client = AppHttpClient.Instance;
        private const string Base = "https://api.modrinth.com/v2";

        private static string? Str(JsonElement e, string nombre) =>
            e.TryGetProperty(nombre, out var p) && p.ValueKind == JsonValueKind.String ? p.GetString() : null;

        /// <summary>Quilt carga también los mods de Fabric, así que se buscan ambos.</summary>
        private static string[] LoadersCompatibles(string loader)
        {
            string l = loader.ToLowerInvariant();
            return l == "quilt" ? new[] { "quilt", "fabric" } : new[] { l };
        }

        public static async Task<List<ModInfo>> BuscarMods(string busqueda, string? loader, string version, int offset = 0, int limite = 30, string? categoria = null, string tipoProyecto = "mod")
        {
            bool usaLoader = tipoProyecto == "mod";
            if (string.IsNullOrEmpty(version) || (usaLoader && string.IsNullOrEmpty(loader))) return new List<ModInfo>();

            try
            {
                var grupos = new List<string>();
                if (usaLoader) grupos.Add("[" + string.Join(",", LoadersCompatibles(loader!).Select(l => $"\"categories:{l}\"")) + "]");
                grupos.Add($"[\"versions:{version}\"]");
                grupos.Add($"[\"project_type:{tipoProyecto}\"]");
                if (!string.IsNullOrEmpty(categoria)) grupos.Add($"[\"categories:{categoria.ToLower()}\"]");
                string facets = "[" + string.Join(",", grupos) + "]";

                string indexOpt = string.IsNullOrEmpty(busqueda) ? "downloads" : "relevance";

                string url = $"{Base}/search?query={Uri.EscapeDataString(busqueda)}&facets={Uri.EscapeDataString(facets)}&index={indexOpt}&limit={limite}&offset={offset}";
                string json = await client.GetStringAsync(url);

                using (JsonDocument doc = JsonDocument.Parse(json))
                {
                    var hits = doc.RootElement.GetProperty("hits");
                    return JsonSerializer.Deserialize<List<ModInfo>>(hits.GetRawText()) ?? new List<ModInfo>();
                }
            }
            catch (Exception ex)
            {
                LogService.Warn("Error al buscar en Modrinth", ex);
                return new List<ModInfo>();
            }
        }
        public static async Task<List<string>> ObtenerVersionesMinecraftAsync()
        {
            try
            {
                string json = await client.GetStringAsync($"{Base}/tag/game_version");
                using var doc = JsonDocument.Parse(json);
                var lista = new List<string>();
                foreach (var v in doc.RootElement.EnumerateArray())
                {
                    if (Str(v, "version_type") == "release" && Str(v, "version") is string nombre) lista.Add(nombre);
                }
                return lista;
            }
            catch (Exception ex)
            {
                LogService.Warn("Error obteniendo versiones de Minecraft", ex);
                return new List<string>();
            }
        }

        /// <summary>id de proyecto → (nombre, icono). Vacío si falla.</summary>
        public static async Task<Dictionary<string, (string Nombre, string? Icono)>> ObtenerInfoProyectosAsync(IEnumerable<string> ids)
        {
            var r = new Dictionary<string, (string, string?)>(StringComparer.OrdinalIgnoreCase);
            try
            {
                foreach (var lote in ids.Where(i => !string.IsNullOrEmpty(i)).Distinct().Chunk(100))
                {
                    string lista = "[" + string.Join(",", lote.Select(i => $"\"{i}\"")) + "]";
                    using var resp = await client.GetAsync($"{Base}/projects?ids={Uri.EscapeDataString(lista)}");
                    if (!resp.IsSuccessStatusCode) continue;
                    using var doc = JsonDocument.Parse(await resp.Content.ReadAsStringAsync());
                    if (doc.RootElement.ValueKind != JsonValueKind.Array) continue;
                    foreach (var pr in doc.RootElement.EnumerateArray())
                    {
                        string? id = Str(pr, "id"), titulo = Str(pr, "title");
                        if (!string.IsNullOrEmpty(id) && !string.IsNullOrEmpty(titulo)) r[id] = (titulo, Str(pr, "icon_url"));
                    }
                }
            }
            catch (Exception ex) { LogService.Warn("Error obteniendo información de proyectos de Modrinth", ex); }
            return r;
        }

        public static async Task<Dictionary<string, string>?> ObtenerProjectIdsPorHashAsync(List<string> hashesSha1)
        {
            var resultado = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            if (hashesSha1.Count == 0) return resultado;

            try
            {
                string cuerpo = JsonSerializer.Serialize(new { hashes = hashesSha1, algorithm = "sha1" });
                using var contenido = new StringContent(cuerpo, Encoding.UTF8, "application/json");
                using var respuesta = await client.PostAsync($"{Base}/version_files", contenido);
                if (!respuesta.IsSuccessStatusCode) return null;

                string json = await respuesta.Content.ReadAsStringAsync();
                using JsonDocument doc = JsonDocument.Parse(json);
                if (doc.RootElement.ValueKind == JsonValueKind.Object)
                {
                    foreach (var entrada in doc.RootElement.EnumerateObject())
                    {
                        string? pid = Str(entrada.Value, "project_id");
                        if (!string.IsNullOrEmpty(pid)) resultado[entrada.Name] = pid;
                    }
                }
                return resultado;
            }
            catch (Exception ex)
            {
                LogService.Warn("Error identificando mods por hash", ex);
                return null;
            }
        }
        /// <summary>
        /// Busca en Modrinth archivos idénticos (mismo SHA-1) y devuelve hash → URL de cdn.modrinth.com.
        /// Sirve para conseguir mods de CurseForge cuyo autor bloquea las descargas desde launchers
        /// pero que también publica el mismo archivo en Modrinth. Devuelve vacío si falla.
        /// </summary>
        public static async Task<Dictionary<string, string>> ObtenerUrlsPorHashAsync(IEnumerable<string> hashesSha1)
        {
            var resultado = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            var lista = hashesSha1.Where(h => !string.IsNullOrWhiteSpace(h)).Select(h => h.ToLowerInvariant()).Distinct().ToList();
            if (lista.Count == 0) return resultado;

            try
            {
                foreach (var lote in lista.Chunk(200))
                {
                    string cuerpo = JsonSerializer.Serialize(new { hashes = lote, algorithm = "sha1" });
                    using var contenido = new StringContent(cuerpo, Encoding.UTF8, "application/json");
                    using var respuesta = await client.PostAsync($"{Base}/version_files", contenido);
                    if (!respuesta.IsSuccessStatusCode) continue;

                    using JsonDocument doc = JsonDocument.Parse(await respuesta.Content.ReadAsStringAsync());
                    if (doc.RootElement.ValueKind != JsonValueKind.Object) continue;

                    foreach (var entrada in doc.RootElement.EnumerateObject())
                    {
                        if (!entrada.Value.TryGetProperty("files", out var archivos) || archivos.ValueKind != JsonValueKind.Array) continue;
                        foreach (var a in archivos.EnumerateArray())
                        {
                            if (!a.TryGetProperty("hashes", out var hs) || !string.Equals(Str(hs, "sha1"), entrada.Name, StringComparison.OrdinalIgnoreCase)) continue;
                            string? url = Str(a, "url");
                            if (!string.IsNullOrEmpty(url)) { resultado[entrada.Name] = url; break; }
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                LogService.Warn("Error buscando archivos en Modrinth por hash", ex);
            }
            return resultado;
        }

        public record ActualizacionArchivo(string Url, string NombreArchivo, string Sha1, string Version);

        /// <summary>
        /// Para cada SHA-1 instalado, la versión más nueva compatible (POST /version_files/update).
        /// Solo devuelve los que tienen un archivo distinto al actual. Vacío si falla.
        /// </summary>
        public static async Task<Dictionary<string, ActualizacionArchivo>> BuscarActualizacionesAsync(
            IEnumerable<string> hashesSha1, string versionMC, TipoComplemento tipo, string? loader)
        {
            var resultado = new Dictionary<string, ActualizacionArchivo>(StringComparer.OrdinalIgnoreCase);
            var lista = hashesSha1.Where(h => !string.IsNullOrWhiteSpace(h)).Select(h => h.ToLowerInvariant()).Distinct().ToList();
            if (lista.Count == 0 || string.IsNullOrEmpty(versionMC)) return resultado;

            string[] loaders = tipo switch
            {
                TipoComplemento.Mod => LoadersCompatibles(loader ?? ""),
                TipoComplemento.Textura => new[] { "minecraft" },
                _ => new[] { "iris", "optifine", "canvas", "vanilla" }
            };
            var revisar = new List<(string Hash, string ProjectId)>();

            try
            {
                foreach (var lote in lista.Chunk(200))
                {
                    string cuerpo = JsonSerializer.Serialize(new { hashes = lote, algorithm = "sha1", loaders, game_versions = new[] { versionMC } });
                    using var contenido = new StringContent(cuerpo, Encoding.UTF8, "application/json");
                    using var respuesta = await client.PostAsync($"{Base}/version_files/update", contenido);
                    if (!respuesta.IsSuccessStatusCode) continue;

                    using JsonDocument doc = JsonDocument.Parse(await respuesta.Content.ReadAsStringAsync());
                    if (doc.RootElement.ValueKind != JsonValueKind.Object) continue;

                    foreach (var entrada in doc.RootElement.EnumerateObject())
                    {
                        if (!entrada.Value.TryGetProperty("files", out var archivos) || archivos.ValueKind != JsonValueKind.Array) continue;
                        JsonElement? elegido = null;
                        foreach (var a in archivos.EnumerateArray())
                        {
                            if (elegido == null) elegido = a;
                            if (a.TryGetProperty("primary", out var p) && p.ValueKind == JsonValueKind.True) { elegido = a; break; }
                        }
                        if (elegido is not JsonElement f) continue;

                        string? url = Str(f, "url"), nombre = Str(f, "filename");
                        string? sha1 = f.TryGetProperty("hashes", out var hs) ? Str(hs, "sha1") : null;
                        if (string.IsNullOrEmpty(url) || string.IsNullOrEmpty(nombre) || string.IsNullOrEmpty(sha1)) continue;
                        if (string.Equals(sha1, entrada.Name, StringComparison.OrdinalIgnoreCase)) continue; // ya es la última

                        // Modrinth devuelve la última a secas: si es beta/alpha y el usuario prefiere estables, se busca la última release.
                        if (!Core.PreferirUltimaVersion && (Str(entrada.Value, "version_type") ?? "release") != "release")
                        {
                            if (Str(entrada.Value, "project_id") is string pid) revisar.Add((entrada.Name, pid));
                            continue;
                        }

                        resultado[entrada.Name] = new ActualizacionArchivo(url, nombre, sha1.ToLowerInvariant(), Str(entrada.Value, "version_number") ?? "");
                    }
                }

                await Parallel.ForEachAsync(revisar, new ParallelOptions { MaxDegreeOfParallelism = 4 }, async (r, _) =>
                {
                    var versiones = await ObtenerListaVersiones(r.ProjectId, versionMC, tipo == TipoComplemento.Mod ? loader : null);
                    var estable = ModVersion.Elegir(versiones);
                    if (estable == null || estable.Tipo != "release" || string.IsNullOrEmpty(estable.Sha1)) return;
                    if (string.Equals(estable.Sha1, r.Hash, StringComparison.OrdinalIgnoreCase)) return;
                    // Si lo instalado es más nuevo que la última estable (p. ej. una beta elegida a mano), no se baja de versión.
                    int idxActual = versiones.FindIndex(v => string.Equals(v.Sha1, r.Hash, StringComparison.OrdinalIgnoreCase));
                    if (idxActual >= 0 && idxActual < versiones.IndexOf(estable)) return;
                    lock (resultado)
                        resultado[r.Hash] = new ActualizacionArchivo(estable.UrlDescarga, estable.NombreArchivo, estable.Sha1, estable.NombreVersion);
                });
            }
            catch (Exception ex)
            {
                LogService.Warn("Error buscando actualizaciones en Modrinth", ex);
            }
            return resultado;
        }

        public static ModVersion? ParsearVersion(JsonElement v)
        {
            try
            {
                if (!v.TryGetProperty("files", out var archivos) || archivos.ValueKind != JsonValueKind.Array || archivos.GetArrayLength() == 0)
                    return null;

                JsonElement archivo = archivos[0];
                foreach (var a in archivos.EnumerateArray())
                {
                    if (a.TryGetProperty("primary", out var p) && p.ValueKind == JsonValueKind.True) { archivo = a; break; }
                }

                string? fechaRaw = Str(v, "date_published");
                string? fechaBonita = DateTime.TryParse(fechaRaw, out DateTime d) ? d.ToString("dd/MM/yyyy") : fechaRaw;

                var version = new ModVersion
                {
                    ProjectId = Str(v, "project_id") ?? "",
                    VersionId = Str(v, "id") ?? "",
                    NombreVersion = Str(v, "name") ?? "",
                    Tipo = Str(v, "version_type") ?? "release",
                    Fecha = fechaBonita ?? "",
                    NombreArchivo = Str(archivo, "filename") ?? "",
                    UrlDescarga = Str(archivo, "url") ?? "",
                    Sha1 = archivo.TryGetProperty("hashes", out var hsv) ? Str(hsv, "sha1")?.ToLowerInvariant() : null
                };
                if (version.NombreArchivo == "" || version.UrlDescarga == "") return null;

                if (v.TryGetProperty("dependencies", out var deps) && deps.ValueKind == JsonValueKind.Array)
                {
                    foreach (var dep in deps.EnumerateArray())
                    {
                        if (Str(dep, "dependency_type") != "required") continue;
                        string? pid = Str(dep, "project_id");
                        string? vid = Str(dep, "version_id");
                        if (pid == null && vid == null) continue;
                        version.Requeridas.Add(new DependenciaMod { ProjectId = pid, VersionId = vid });
                    }
                }
                return version;
            }
            catch { return null; }
        }

        public static async Task<List<ModVersion>> ObtenerListaVersiones(string projectId, string versionMC, string? loader)
        {
            if (string.IsNullOrEmpty(projectId)) return new List<ModVersion>();

            try
            {
                string versiones = Uri.EscapeDataString($"[\"{versionMC}\"]");
                string url = $"{Base}/project/{Uri.EscapeDataString(projectId)}/version?game_versions={versiones}";
                if (!string.IsNullOrEmpty(loader))
                    url += "&loaders=" + Uri.EscapeDataString("[" + string.Join(",", LoadersCompatibles(loader).Select(l => $"\"{l}\"")) + "]");
                string json = await client.GetStringAsync(url);
                var listaResultados = new List<ModVersion>();

                using (JsonDocument doc = JsonDocument.Parse(json))
                {
                    if (doc.RootElement.ValueKind == JsonValueKind.Array)
                    {
                        foreach (var versionJson in doc.RootElement.EnumerateArray())
                        {
                            var mv = ParsearVersion(versionJson);
                            if (mv != null) listaResultados.Add(mv);
                        }
                    }
                }
                return listaResultados;
            }
            catch (Exception ex)
            {
                LogService.Warn("Error obteniendo versiones", ex);
                return new List<ModVersion>();
            }
        }
        public static async Task<ModVersion?> ObtenerVersionPorIdAsync(string versionId)
        {
            try
            {
                string json = await client.GetStringAsync($"{Base}/version/{Uri.EscapeDataString(versionId)}");
                using var doc = JsonDocument.Parse(json);
                return ParsearVersion(doc.RootElement);
            }
            catch (Exception ex)
            {
                LogService.Warn($"Error obteniendo versión {versionId}", ex);
                return null;
            }
        }

        private static async Task<string> ObtenerTituloProyectoAsync(string projectId)
        {
            try
            {
                string json = await client.GetStringAsync($"{Base}/project/{Uri.EscapeDataString(projectId)}");
                using var doc = JsonDocument.Parse(json);
                return Str(doc.RootElement, "title") ?? projectId;
            }
            catch { return projectId; }
        }
        public static async Task<ResultadoDependencias> ResolverDependenciasAsync(
            ModVersion baseVersion, string versionMC, string loader, int maxMods = 50)
        {
            var resultado = new ResultadoDependencias();
            var vistos = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var cola = new Queue<ModVersion>();

            if (!string.IsNullOrEmpty(baseVersion.ProjectId)) vistos.Add(baseVersion.ProjectId);
            cola.Enqueue(baseVersion);

            while (cola.Count > 0)
            {
                if (resultado.Descargas.Count >= maxMods)
                {
                    LogService.Info($"Límite de {maxMods} mods alcanzado al resolver dependencias.");
                    break;
                }

                var actual = cola.Dequeue();
                resultado.Descargas.Add(actual);

                foreach (var dep in actual.Requeridas)
                {
                    ModVersion? elegida = null;
                    string? projectId = dep.ProjectId;

                    if (!string.IsNullOrEmpty(dep.VersionId))
                    {
                        elegida = await ObtenerVersionPorIdAsync(dep.VersionId);
                        if (elegida != null && !string.IsNullOrEmpty(elegida.ProjectId)) projectId = elegida.ProjectId;
                    }

                    if (string.IsNullOrEmpty(projectId)) continue;
                    if (!vistos.Add(projectId)) continue;

                    if (elegida == null)
                    {
                        var candidatas = await ObtenerListaVersiones(projectId, versionMC, loader);
                        elegida = ModVersion.Elegir(candidatas);
                    }

                    if (elegida != null) cola.Enqueue(elegida);
                    else resultado.SinVersionCompatible.Add(await ObtenerTituloProyectoAsync(projectId));
                }
            }
            return resultado;
        }

    }
}