#!/bin/bash

# Auto-detect all USB interface names and store them in an array
# (Captures anything starting with wlx or wlan)
NICS=($(iw dev | awk '$1=="Interface"{print $2}' | grep -E "^wlx|^wlan"))

# Check if the array is empty
if [ ${#NICS[@]} -eq 0 ]; then
    echo "❌ No wireless interfaces found. Are the USB antennas plugged in?"
    exit 1
fi

echo "📡 Found ${#NICS[@]} interface(s): ${NICS[*]}"
echo "========================================================"

# Loop through each interface found and apply the configuration
for NIC in "${NICS[@]}"; do
    echo "⚙️ Configuring $NIC for Monitor Mode..."

    # Drop the link and detach from OS network management
    sudo nmcli dev set "$NIC" managed no
    sudo ip link set dev "$NIC" down

    # Force monitor mode
    sudo iw dev "$NIC" set type monitor

    # Bring the link up and lock the channel
    sudo ip link set dev "$NIC" up
    sudo iw dev "$NIC" set channel 6 HT40+

    # Lower transmit power to prevent near-field deafening
    sudo iw dev "$NIC" set txpower fixed 500

    echo "✅ $NIC configured successfully."
    echo "--------------------------------------------------------"
done

echo "📊 Final State Verification:"
for NIC in "${NICS[@]}"; do
    iw dev "$NIC" info
    echo "--------------------------------------------------------"
done
