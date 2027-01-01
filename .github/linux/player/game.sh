#!/bin/bash
# A Wii U game's folder at $1 with the program $2 in it, named as Trap Team is so
# that Omoio has its portal menu for it.
id=0005000010FFFF01
name="Skylanders Trap Team"
mkdir -p "$1"/{code,meta,content}
cp "$2" "$1/code/title.rpx"
echo "made up" > "$1/content/readme.txt"
cat > "$1/code/app.xml" <<X
<?xml version="1.0" encoding="utf-8"?>
<app type="complex" access="777">
<version type="unsignedInt" length="4">15</version>
<os_version type="hexBinary" length="8">000500101000400A</os_version>
<title_id type="hexBinary" length="8">$id</title_id>
<title_version type="hexBinary" length="2">0000</title_version>
<sdk_version type="unsignedInt" length="4">21213</sdk_version>
<app_type type="hexBinary" length="4">80000000</app_type>
<group_id type="hexBinary" length="4">0000FF01</group_id>
</app>
X
cat > "$1/code/cos.xml" <<X
<?xml version="1.0" encoding="utf-8"?>
<app type="complex" access="777">
<argstr type="string" length="4096">title.rpx</argstr>
</app>
X
cat > "$1/meta/meta.xml" <<X
<?xml version="1.0" encoding="utf-8"?>
<menu type="complex" access="777">
<product_code type="string" length="32">WUP-P-MADE</product_code>
<title_id type="hexBinary" length="8">$id</title_id>
<title_version type="hexBinary" length="2">0000</title_version>
<region type="hexBinary" length="4">FFFFFFFF</region>
<longname_en type="string" length="512">$name</longname_en>
<shortname_en type="string" length="256">$name</shortname_en>
</menu>
X
