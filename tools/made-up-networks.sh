#!/bin/sh
# Runs a command on a computer of two made-up private networks and no way out.
#
# The phone page can open a port on every network, and its tests must not do
# that on yours. Only Linux can do this, and it needs `ip` (iproute2) and
# unprivileged user namespaces, which some distributions turn off.
exec unshare -rn sh -c '
set -e
ip link set lo up
for n in 1 2; do
  ip link add net$n type veth peer name peer$n
  ip link set peer$n up
  ip link set net$n up
done
ip addr add 192.168.77.5/24 dev net1
ip addr add 10.99.0.7/24 dev net2
ip route add default via 10.99.0.1
export QUOTA_TEST_NETWORKS=made-up
user=$1 group=$2
shift 2
# Back to the person'"'"'s own user, which the browser and the tests expect.
exec unshare -U --map-user="$user" --map-group="$group" "$@"
' sh "$(id -u)" "$(id -g)" "$@"
