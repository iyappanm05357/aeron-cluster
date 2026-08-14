#!/usr/bin/env bash
# Builds a working sbe-tool.jar equivalent straight from source with javac,
# bypassing Gradle/Maven entirely (sbe-tool's only dependency is Agrona +
# the JDK's built-in XML libs). Useful on locked-down networks where
# Maven Central / Gradle's services are unreachable, but works anywhere.
#
# Usage: ./build_sbe_tool.sh [output_dir]   (default: ./sbe-tool-build)
set -euo pipefail

OUT_DIR="${1:-$(pwd)/sbe-tool-build}"
SBE_TAG="1.39.0"

mkdir -p "$OUT_DIR"
cd "$OUT_DIR"

if [ ! -d sbe ]; then
  git clone --depth 1 --branch "$SBE_TAG" https://github.com/aeron-io/simple-binary-encoding.git sbe
fi
if [ ! -d agrona ]; then
  git clone --depth 1 https://github.com/aeron-io/agrona.git agrona
fi

mkdir -p classes
find agrona/agrona/src/main/java -name "*.java" > agrona_sources.txt
find sbe/sbe-tool/src/main/java -name "*.java" > sbe_sources.txt

echo "Compiling Agrona..."
javac -nowarn -d classes @agrona_sources.txt

echo "Compiling sbe-tool..."
javac -nowarn -cp classes -d classes @sbe_sources.txt

echo "Copying resources (XSD schema)..."
cp -r sbe/sbe-tool/src/main/resources/* classes/

echo "Done. Classpath ready at: $OUT_DIR/classes"
echo
echo "Generate Rust code from a schema with:"
echo "  java -cp $OUT_DIR/classes \\"
echo "       -Dsbe.output.dir=<out_dir> \\"
echo "       -Dsbe.target.language=Rust \\"
echo "       uk.co.real_logic.sbe.SbeTool <schema.xml>"
