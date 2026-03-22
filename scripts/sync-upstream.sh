#!/bin/bash
# sync-upstream.sh - Sincroniza fork con upstream

set -e

echo "🔄 Sincronizando fork con upstream..."

# Verificar remote upstream
if ! git remote | grep -q "upstream"; then
    echo "➕ Agregando remote upstream..."
    git remote add upstream https://github.com/run-llama/liteparse.git
fi

# Fetch upstream
echo "📥 Fetching upstream..."
git fetch upstream

# Checkout main
echo "🔀 Checkout main..."
git checkout main

# Merge upstream/main
echo "🔗 Merging upstream/main..."
git merge upstream/main

# Push a origin
echo "📤 Pushing a origin..."
git push origin main

echo "✅ ¡Sincronización completa!"
