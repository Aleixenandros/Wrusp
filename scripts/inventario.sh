#!/usr/bin/env bash
# Inventario de lo que Wrusp usa y no es suyo: compilador, dependencias de
# Cargo, herramientas del CI, entorno Flatpak y bibliotecas del sistema.
#
#   ./scripts/inventario.sh            # informe en Markdown por la salida
#
# Lo ejecuta cada mes `.github/workflows/inventario.yml` y se puede lanzar a
# mano desde la raíz del repositorio. Dependabot ya propone cada semana las
# actualizaciones de Cargo y de las acciones; esto mira lo que él no ve.
#
# El informe separa cuatro cosas, porque no piden lo mismo:
#   · actualizaciones compatibles: entran con `cargo update`;
#   · cambios de API: una versión mayor nueva, hay que adaptar código;
#   · versiones retiradas o con aviso de seguridad;
#   · paquetes que su proyecto ya ha publicado y la distribución aún no trae.
#
# Solo falla (código 1) si las versiones de Cargo.toml, tauri.conf.json y
# AppStream no dicen lo mismo: lo demás es para leerlo, no para bloquear.
set -uo pipefail

cd "$(dirname "$0")/.."
AGENTE="inventario-de-dependencias"
fallo=0

# Última versión estable de un paquete de crates.io.
ultima_de_crates() {
  curl -fsS -A "$AGENTE" "https://crates.io/api/v1/crates/$1" 2>/dev/null |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["crate"]["max_stable_version"])' 2>/dev/null ||
    echo "sin respuesta"
}

echo "# Inventario de dependencias · $(date +%Y-%m-%d)"
echo

# ── Versión de Wrusp en sus tres sitios ──────────────────────────────────────
echo "## Versión de Wrusp"
echo
cargo_v=$(grep -m1 '^version = ' src-tauri/Cargo.toml | cut -d'"' -f2)
tauri_v=$(python3 -c 'import json; print(json.load(open("src-tauri/tauri.conf.json"))["version"])')
appstream_v=$(grep -m1 -o '<release version="[^"]*"' distribution/org.wrusp.Wrusp.metainfo.xml | cut -d'"' -f2)
echo "| Cargo.toml | tauri.conf.json | AppStream |"
echo "|---|---|---|"
echo "| $cargo_v | $tauri_v | $appstream_v |"
echo
if [ "$cargo_v" = "$tauri_v" ] && [ "$cargo_v" = "$appstream_v" ]; then
  echo "Las tres coinciden."
else
  echo "**No coinciden.** La última versión de \`distribution/org.wrusp.Wrusp.metainfo.xml\` tiene que ser la de Cargo y la de Tauri."
  fallo=1
fi
echo

# ── Compilador ───────────────────────────────────────────────────────────────
echo "## Compilador"
echo
fijado=$(sed -n 's/^channel = "\(.*\)"/\1/p' src-tauri/rust-toolchain.toml)
estable=$(curl -fsS -A "$AGENTE" https://static.rust-lang.org/dist/channel-rust-stable.toml 2>/dev/null |
  awk '/^\[pkg.rust\]/ { dentro = 1; next } dentro && /^version = / { split($3, v, "\""); print v[2]; exit }')
echo "Fijado en \`rust-toolchain.toml\`: **$fijado**. Último estable publicado: **${estable:-sin respuesta}**."
echo

# ── Dependencias de Cargo ────────────────────────────────────────────────────
echo "## Dependencias de Cargo"
echo
plan=$(cd src-tauri && cargo update --dry-run --verbose 2>&1)
echo "### Actualizaciones compatibles"
echo
compatibles=$(echo "$plan" | grep -E '^\s+(Updating|Adding|Removing) ' | grep -v 'crates.io index' || true)
if [ -n "$compatibles" ]; then
  echo '```'
  echo "$compatibles"
  echo '```'
else
  echo "Ninguna: \`Cargo.lock\` ya tiene lo último compatible."
fi
echo
# `Unchanged x v1 (available: v2)`: o hay una versión mayor nueva —cambio de
# API— o es una compatible que otra dependencia no deja subir todavía.
quedan=$(echo "$plan" | sed -n 's/^ *Unchanged \([^ ]*\) v\([^ ]*\) (available: v\([^)]*\))/\1 \2 \3/p' |
  python3 -c '
import sys
def rama(v):
    p = v.split("+")[0].split("-")[0].split(".")
    return p[0] if p[0] != "0" else ".".join(p[:2])
for linea in sys.stdin:
    nombre, tiene, hay = linea.split()
    print("api" if rama(tiene) != rama(hay) else "retenida", nombre, tiene, "→", hay)
' || true)
echo "### Cambios de API (versión mayor nueva)"
echo
mayores=$(echo "$quedan" | sed -n 's/^api //p')
if [ -n "$mayores" ]; then
  echo '```'
  echo "$mayores"
  echo '```'
else
  echo "Ninguno."
fi
echo
retenidas=$(echo "$quedan" | sed -n 's/^retenida //p')
if [ -n "$retenidas" ]; then
  echo "Compatibles que otra dependencia retiene por ahora:"
  echo
  echo '```'
  echo "$retenidas"
  echo '```'
  echo
fi
echo "### Versiones retiradas o con aviso"
echo
if (cd src-tauri && cargo deny --version >/dev/null 2>&1); then
  avisos=$(cd src-tauri && cargo deny --all-features check advisories 2>&1 | grep -E '^(error|warning)\[' | sort | uniq -c || true)
  if [ -n "$avisos" ]; then
    echo '```'
    echo "$avisos"
    echo '```'
  else
    echo "Ninguna (\`cargo deny check advisories\`)."
  fi
else
  echo "Sin comprobar: \`cargo-deny\` no está instalado aquí."
fi
echo

# ── Herramientas del CI ──────────────────────────────────────────────────────
echo "## Herramientas fijadas en los flujos"
echo
echo "| Herramienta | Fijada | Última en crates.io |"
echo "|---|---|---|"
for herramienta in cargo-deny cargo-cyclonedx tauri-cli; do
  fijada=$(grep -ho "$herramienta@[0-9][0-9.]*" .github/workflows/*.yml | sort -u | cut -d@ -f2 | paste -sd' ' -)
  echo "| $herramienta | ${fijada:-sin fijar} | $(ultima_de_crates "$herramienta") |"
done
echo
echo "Las acciones (\`uses:\`) las revisa Dependabot cada semana."
echo

# ── Flatpak ──────────────────────────────────────────────────────────────────
echo "## Entorno Flatpak"
echo
rama=$(sed -n "s/^runtime-version: '\(.*\)'/\1/p" distribution/flatpak/org.wrusp.Wrusp.yaml)
echo "El manifiesto pide \`org.gnome.Platform//$rama\`."
echo
# El remoto puede ser de usuario o de sistema (y el de sistema, filtrado por
# la distribución): se pregunta a los dos.
ramas=""
if command -v flatpak >/dev/null 2>&1; then
  ramas=$({
    flatpak remote-ls --user --runtime --all flathub --columns=application,branch,options 2>/dev/null
    flatpak remote-ls --system --runtime --all flathub --columns=application,branch,options 2>/dev/null
  } | awk '$1 == "org.gnome.Platform" && $2 ~ /^[0-9]+$/ { print $2, ($3 ~ /^eol/ ? "fuera de soporte" : "con soporte") }' |
    sort -n -u | tail -6)
fi
if [ -n "$ramas" ]; then
  echo '```'
  echo "$ramas"
  echo '```'
  echo
  estado=$(echo "$ramas" | awk -v r="$rama" '$1 == r { print $2, $3, $4 }')
  case "$estado" in
    "con soporte"*) echo "La rama $rama sigue con soporte." ;;
    "") echo "**La rama $rama ya no está en Flathub.**" ;;
    *) echo "**La rama $rama está fuera de soporte en Flathub.**" ;;
  esac
else
  echo "Sin comprobar: aquí no hay \`flatpak\` con el remoto de Flathub."
fi
echo

# ── Bibliotecas del sistema ──────────────────────────────────────────────────
echo "## Bibliotecas del sistema"
echo
if command -v dnf >/dev/null 2>&1 && command -v rpm >/dev/null 2>&1; then
  PAQUETES="webkit2gtk4.1 javascriptcoregtk4.1 gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-libav glib2 pango gtk3 librsvg2 libayatana-appindicator-gtk3 pipewire wireplumber xdg-dbus-proxy"
  echo "Instaladas en este equipo y lo que ofrece la distribución:"
  echo
  echo '```'
  # shellcheck disable=SC2086
  rpm -q --qf '%{NAME} %{VERSION}-%{RELEASE}\n' $PAQUETES 2>/dev/null | grep -v 'no está instalado\|is not installed' | sort -u
  echo '```'
  echo
  # shellcheck disable=SC2086
  pendientes=$(dnf -q --refresh repoquery --upgrades --qf '%{name} %{version}-%{release}\n' $PAQUETES 2>/dev/null || true)
  if [ -n "$pendientes" ]; then
    echo "Con actualización en los repositorios (se aplican con el gestor de paquetes):"
    echo
    echo '```'
    echo "$pendientes"
    echo '```'
  else
    echo "Sin actualizaciones pendientes en los repositorios."
  fi
  echo
  echo "Lo que la distribución aún no trae se mira en el proyecto de cada una: [WebKitGTK](https://webkitgtk.org/) y [GStreamer](https://gstreamer.freedesktop.org/news/)."
else
  echo "Sin comprobar: hace falta un equipo con \`rpm\` y \`dnf\` (el de pruebas es Fedora). En el runner solo se compila contra las de Ubuntu."
fi
echo

exit "$fallo"
