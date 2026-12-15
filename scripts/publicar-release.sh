#!/usr/bin/env bash
# Cria o Release vX.Y.Z no GitHub e sobe os pacotes como assets. Os apps se atualizam a partir
# do Release mais novo (não marcado como rascunho nem pré-lançamento).
# uso: scripts/publicar-release.sh <versão> <pasta com os pacotes> <arquivo de notas.md> [commit]
# Nomes que os apps procuram (o fim do nome é o que importa):
#   *-windows-atualizacao.zip   *-android-leve.apk   *-android-completo.apk   *-singos-atualizacao.tar
set -euo pipefail
V=${1:?versão}; DIR=${2:?pasta}; NOTAS=${3:?notas}; ALVO=${4:-main}
REPO=${REPO:-coelhonn-ctrl/sing-arcade}
id=$(gh api "repos/$REPO/releases" -f tag_name="v$V" -f target_commitish="$ALVO" -f name="Sing Arcade $V" \
     -F body=@"$NOTAS" -F draft=true --jq .id)
echo "release $id (rascunho)"
for f in "$DIR"/*; do
  n=$(basename "$f")
  for t in 1 2 3 4; do
    gh api -X POST "https://uploads.github.com/repos/$REPO/releases/$id/assets?name=$n" \
      -H "Content-Type: application/octet-stream" --input "$f" --jq '.name + " " + (.size|tostring)' && break
    echo "falhou ($t), tentando de novo"; sleep $((t * 5))
  done
done
# só publica (e os apps só enxergam) depois de todos os arquivos no lugar
gh api -X PATCH "repos/$REPO/releases/$id" -F draft=false --jq .html_url
