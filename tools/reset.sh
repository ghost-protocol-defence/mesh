#export NIC=wlxfc221c50099d
export NIC=wlxfc221c400be5
ethtool -i $NIC
sudo nmcli dev set $NIC managed no # Tell network manager to not use this device
sudo ip link set $NIC down
sudo iw dev $NIC set type monitor # Set the device into monitor mode
sudo ip link set $NIC up

# Set channel and bandwidth
sudo iw dev $NIC set channel 6 HT40+
