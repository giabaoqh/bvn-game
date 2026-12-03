# BVN Native Online — Multiplayer User Guide (Preview)

Play **Bleach vs Naruto 3.5** natively on Arch Linux or Windows with **zero central game servers** and **zero server cost** — directly from the in-game UI without opening a Terminal.

---

## 1. Launching & First-Time Setup

1. Launch `bvn-native` directly from your file manager or desktop launcher (portable bundles work from any directory).
2. In the **Main Menu**:
   - **Local Multiplayer**: Play 2-Player Versus on the same keyboard.
   - **Online Multiplayer**: Play over Local Wi-Fi / LAN or over the Internet with a friend.
   - **Training Mode**: Practice combos, damage, and frame timings.
   - **Settings**: Configure Screen Resolution (`800x600` up to `2560x1440`, Windowed / Borderless / Fullscreen), Audio Volume, Key Bindings, Network Defaults, and Diagnostics.

---

## 2. Playing on Local Wi-Fi / LAN

1. Select **Online Multiplayer -> Host LAN Room** on Player 1's PC.
2. Check the auto-detected **LAN Connect IP:Port** shown on screen, keep **LAN Discovery Broadcast** enabled if you're on the same Wi-Fi/router, and select **Start Room**.
3. On Player 2's PC:
   - Open **Online Multiplayer -> Discover LAN Rooms** and click the discovered room, **or**
   - Open **Online Multiplayer -> Join LAN Room**, enter Player 1's IP & Port (or paste `IP:PORT`), and select **Join**.
4. Both players pick characters, assists, and stage inside the **Room Lobby** (or switch stages at any time), press **Ready** (`F1`/`F2` or **Toggle Ready** button), and Host presses **Start Match**.

---

## 3. Playing Online with a Friend (Internet P2P — Zero Server Cost, Experimental)

Because there is no paid matchmaking server, you and your friend swap short encrypted **Connection Codes** over Discord, Telegram, Matrix, or any chat app:

### Host (Player 1)
1. Go to **Online Multiplayer -> Create Internet Room**.
2. **(Optional)** Enable **STUN Discovery** with your consent (`Settings -> Network` or inside **Advanced Settings**) so the game can discover your public IP:Port across routers. No personal data is stored on any game server; STUN only echoes your IP:Port back to you.
3. Click **Create Invite** (`Step 1`). Once your Invite Code appears, click **Copy Invite Code** (or **Save Invite File** if your desktop clipboard tool isn't installed).
4. Send the Invite Code to your friend.
5. Wait for your friend to send back their **Reply Code**. Click **Paste Reply Code** (or load from file / type into the Reply box), then click **Connect** (`Step 2`).

### Guest (Player 2)
1. Go to **Online Multiplayer -> Join Internet Room**.
2. **(Optional)** Enable **STUN Discovery** with your consent in **Advanced Settings**.
3. Copy your friend's Invite Code, click **Paste Invite Code** (`Step 1`), then click **Generate Reply Code** (`Step 2`).
4. Click **Copy Reply Code** (or save to file) and send it back to the Host (`Step 3`).
5. Click **Connect** (your PC waits cleanly for the Host to import your Reply Code and complete the encrypted `Noise_XX` handshake).

> **Keep-Alive Tip:** If your friend takes a couple of minutes to reply, keep the Internet Room screen open—STUN keepalives monitor your router mapping and tell you honestly if your router expired or changed the port.

---

## 4. What If Direct Connection Fails? (`Internet Fallback`)

Strict Symmetric NATs or school/mobile CGNAT routers can block direct UDP hole punching. If direct P2P cannot connect, the game opens the **Connection Fallback** screen:

1. **Retry Direct Connection**: Try hole punching again on the same sockets.
2. **Switch Local Adapter**: Pick a different network interface (e.g., Ethernet instead of Wi-Fi).
3. **Use Virtual LAN (Tailscale / ZeroTier)**: Select your active **Tailscale (`100.x`) / ZeroTier** interface so both players connect over their encrypted Virtual LAN tunnel (`Noise_XX` stays enabled end-to-end).
4. **Community Relay**: **Not configured** in this zero-cost release. No third-party traffic relay runs silently in the background.

---

## 5. Rematch, Return to Lobby & In-Match Indicators

- **During a Match**: The small indicator at top-center shows your live connection quality (`EXCELLENT` / `GOOD` / `FAIR` / `POOR`), measured RTT in `ms`, transport path (`LAN UDP`, `Direct P2P`, or `Secure Virtual LAN`), and rollback Input Delay (`frames`).
- **After a Match**: Both players vote:
  - **Rematch**: Immediately starts the next match reusing your already-authenticated encrypted session (`Noise_XX` keys & monotonic nonces continue uninterrupted).
  - **Return to Room Lobby**: Sends both players back to the Room Lobby to switch characters, assists, stage, or rules before starting the next match.
  - **Leave Room**: Safely closes the connection and returns to the Multiplayer menu.
