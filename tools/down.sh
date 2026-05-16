#!/bin/bash

NIC1="wlxfc221c400be5"
NIC2="wlxfc221c50099d"

echo "Killing wfb-rs processes..."
sudo killall -q tcpdump simple_txrx bandwidth mesh_node visual_demo 2>/dev/null || true

for NIC in "$NIC1" "$NIC2"; do
    if ip link show "$NIC" >/dev/null 2>&1; then
        echo "Taking down $NIC..."
        sudo ip link set dev "$NIC" down
        sudo nmcli device set "$NIC" managed yes
    else
        echo "$NIC not found — already down or unplugged."
    fi
done

echo "Both antennas down. Safe to unplug."
