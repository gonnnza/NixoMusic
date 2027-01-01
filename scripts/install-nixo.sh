#!/usr/bin/env bash
# Instala el comando `nixo` en ~/.local/bin y prepara el PATH de bash y zsh.
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
BINARY="$ROOT_DIR/target/release/nixomusic"
BIN_DIR="$HOME/.local/bin"
LAUNCHER="$BIN_DIR/nixo"

if [[ ! -x "$BINARY" ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: no existe $BINARY y cargo no está instalado." >&2
    echo "Compilá primero con: cargo build --release --features innertube" >&2
    exit 1
  fi
  echo "Compilando NixoMusic..."
  (cd "$ROOT_DIR" && cargo build --release --features innertube)
fi

mkdir -p -- "$BIN_DIR"

if [[ -e "$LAUNCHER" && ! -L "$LAUNCHER" ]]; then
  echo "Error: ya existe $LAUNCHER y no es un enlace simbólico." >&2
  echo "Movélo o borralo y volvé a ejecutar este script." >&2
  exit 1
fi

ln -sfn -- "$BINARY" "$LAUNCHER"
echo "Comando instalado: $LAUNCHER -> $BINARY"

ensure_rc() {
  local rc_file="$1"
  mkdir -p -- "$(dirname -- "$rc_file")"
  touch -- "$rc_file"

  if grep -Fq '.local/bin' "$rc_file"; then
    echo "PATH ya configurado en $rc_file"
    return
  fi

  {
    printf '\n%s\n' '# >>> nixomusic nixo >>>'
    printf '%s\n' 'case ":$PATH:" in'
    printf '%s\n' '  *":$HOME/.local/bin:"*) ;;'
    printf '%s\n' '  *) export PATH="$HOME/.local/bin:$PATH" ;;'
    printf '%s\n' 'esac'
    printf '%s\n' '# <<< nixomusic nixo <<<'
  } >> "$rc_file"
  echo "PATH actualizado en $rc_file"
}

ensure_rc "$HOME/.bashrc"

# Si el perfil de login de bash no carga .bashrc, también le agregamos el PATH.
if [[ -f "$HOME/.bash_profile" ]] && ! grep -Eq '(^|[[:space:]])(\.|source)[[:space:]]+.*\.bashrc' "$HOME/.bash_profile"; then
  ensure_rc "$HOME/.bash_profile"
fi

ensure_rc "${ZDOTDIR:-$HOME}/.zshrc"

echo
echo "Listo. Abrí una terminal nueva o recargá tu shell:"
echo "  bash: source ~/.bashrc"
echo "  zsh:  source ~/.zshrc"
echo "Después ejecutá:"
echo "  nixo"
