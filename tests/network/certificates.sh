# Certificates of an own signer for a server on this computer, good ones and bad ones.
set -e
# One that ended long ago: a newer openssl refuses 0 days, an older one cannot be told a date.
days() { if [ "$1" != 0 ]; then echo "-days 20"; elif openssl x509 -help 2>&1 | grep -q -- -not_after; then echo "-not_before 20200101000000Z -not_after 20200102000000Z"; else echo "-days 0"; fi; }
key() { if [ $2 = rsa ]; then openssl genrsa -out $1.key 2048 2>/dev/null; else openssl ecparam -name $2 -genkey -noout -out $1.key; fi; }
signer() { key $1 prime256v1; openssl req -x509 -new -key $1.key -subj "/CN=$1" -days 30 -out $1.pem -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign"; }
made() { key $1 $2; openssl req -new -key $1.key -subj "/CN=$1" -out $1.csr; printf "%b" "$4" > $1.ext
  openssl x509 -req -in $1.csr -CA $3.pem -CAkey $3.key -set_serial $RANDOM $(days $5) -extfile $1.ext -out $1.pem 2>/dev/null; cat $1.pem > $1.chain; if [ -f $3.chain ]; then cat $3.chain >> $1.chain; fi; }
L="subjectAltName=DNS:localhost,IP:127.0.0.1"
M="basicConstraints=critical,CA:TRUE\nkeyUsage=keyCertSign"
signer ca; signer other
made good prime256v1 ca "$L" & made rsa rsa ca "$L" & made p384 secp384r1 ca "$L" & made name prime256v1 ca "subjectAltName=DNS:*.test.org,DNS:other.test" &
made client prime256v1 ca "$L\nextendedKeyUsage=clientAuth" & made rule prime256v1 ca "$L\n1.2.3.4=critical,ASN1:NULL" & made nobody prime256v1 ca "basicConstraints=CA:FALSE" & made old prime256v1 ca "$L" 0 &
wait
made stranger prime256v1 other "$L"
made middle secp384r1 ca "$M"; made below rsa middle "$L"; cp below.key short.key; openssl x509 -in below.pem > short.pem; cp short.pem short.chain
made last prime256v1 ca "$M\nbasicConstraints=critical,CA:TRUE,pathlen:0"; made more prime256v1 last "$M"; made deep prime256v1 more "$L"
made under prime256v1 good "$L"
made never prime256v1 ca "$M\nnameConstraints=critical,excluded;DNS:localhost"; made limited prime256v1 never "$L"
printf 'hello from here' > hi.txt
