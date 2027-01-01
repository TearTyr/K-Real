# Makes a Kravo file of sizes.txt: a step in another language.
echo "ALL = ["
while read -r name width height; do echo "    [\"$name\", $width, $height],"; done < sizes.txt
echo "]"
