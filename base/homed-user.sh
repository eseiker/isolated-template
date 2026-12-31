#!/bin/bash
# homed-user.sh NAME [HOMECTL OPTION...]: a user in one encrypted file, /home/NAME.home. It opens at /home/NAME.host,
# and /home/NAME, the home that the desktop has too, is a directory in there
# The homes share the free space of the disk. With --disk-size=50G this one has a size of its own
# homed-user.sh NAME --storage=subvolume: on btrfs, a subvolume instead, which is not encrypted
set -e
if [[ " $* " = *" --storage=subvolume "* ]]; then
    # On the disk it belongs to "nobody", who could read it at any time. So where only root gets
    install -d -m 700 /home/.homes
    options=(--image-path="/home/.homes/$1.homedir")
else
    # A home starts with 1 GiB, homed then shares out what is free. Without a size the first to log in takes the whole disk.
    # The order matters: a size turns the sharing off, the weight turns it on again
    options=(--storage=luks --fs-type=btrfs --disk-size=1G --rebalance-weight=100)
fi
homectl create "$1" --home-dir="/home/$1.host" "${options[@]}" "${@:2}"
ln -sT "$1.host/home" "/home/$1"
# useradd gives these by itself, homectl does not: the next free block
for f in /etc/subuid /etc/subgid; do
    grep -q "^$1:" $f || echo "$1:$(awk -F: '{ e = $2 + $3; if (e > n) n = e } END { print (n > 524288) ? n : 524288 }' $f):65536" >> $f
done
