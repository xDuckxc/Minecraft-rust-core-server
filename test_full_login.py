#!/usr/bin/env python3
"""
Full Minecraft protocol login test - go through all states.
"""

import socket
import struct
import uuid as uuid_lib
import json
import time
import sys

def read_varint(sock):
    """Read a variable-length integer from socket."""
    result = 0
    for i in range(5):
        try:
            byte = sock.recv(1)
            if not byte:
                return None
        except socket.timeout:
            return None
        b = byte[0]
        result |= (b & 0x7f) << (7 * i)
        if (b & 0x80) == 0:
            return result
    raise ValueError("varint too long")

def write_varint(value):
    """Encode a variable-length integer."""
    result = bytearray()
    while (value & 0xffffff80) != 0:
        result.append((value & 0x7f) | 0x80)
        value >>= 7
    result.append(value & 0x7f)
    return bytes(result)

def read_bytes(sock, length):
    """Read exact number of bytes."""
    data = b''
    while len(data) < length:
        chunk = sock.recv(length - len(data))
        if not chunk:
            return None
        data += chunk
    return data

def recv_packet(sock):
    """Receive and parse a packet."""
    length = read_varint(sock)
    if length is None:
        return None, None
    
    data = read_bytes(sock, length)
    if data is None:
        return None, None
    
    packet_id = data[0]
    payload = data[1:]
    return packet_id, payload

def send_packet(sock, packet_id, payload=b''):
    """Send a packet with format."""
    body = bytes([packet_id]) + payload
    length = write_varint(len(body))
    sock.send(length + body)

def login_flow(host, port):
    """Perform complete login flow."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.settimeout(5)
    
    try:
        sock.connect((host, port))
        print(f"[*] Connected to {host}:{port}")
        
        # === Handshake ===
        protocol = 769
        state = 2  # login
        
        handshake = bytearray()
        handshake.extend(write_varint(protocol))
        handshake.extend(write_varint(len(host)))
        handshake.extend(host.encode())
        handshake.extend(struct.pack('>H', port))
        handshake.extend(write_varint(state))
        
        send_packet(sock, 0x00, bytes(handshake))
        print(f"[+] Sent Handshake")
        
        # === Login Start ===
        username = "TestBot"
        login_start = bytearray()
        login_start.extend(write_varint(len(username)))
        login_start.extend(username.encode())
        
        # UUID - use player UUID
        player_uuid = uuid_lib.UUID("12345678-1234-5678-1234-567812345678").bytes
        login_start.extend(player_uuid)
        
        send_packet(sock, 0x00, bytes(login_start))
        print(f"[+] Sent Login Start: {username}")
        
        # Recv Login Success or Disconnect
        packet_id, payload = recv_packet(sock)
        print(f"[*] Received packet: 0x{packet_id:02x}")
        
        if packet_id == 0x02:  # Login Success
            print(f"[+] Got Login Success!")
            # Parse: UUID + username + properties count
            uuid_data = payload[0:16]
            username_len = int.from_bytes(payload[16:18], 'big')
            username_resp = payload[18:18+username_len].decode()
            print(f"    UUID: {uuid_data.hex()}")
            print(f"    Username: {username_resp}")
            
            # === Send LoginAcknowledged (0x03) to enter Configuration state ===
            send_packet(sock, 0x03, b'')
            print(f"[+] Sent LoginAcknowledged - entering Configuration state")
            
            time.sleep(0.1)
            
            # Read registry/configuration data
            for i in range(50):  # Read up to 50 packets
                try:
                    pkt_id, pkt_data = recv_packet(sock)
                    if pkt_id is None:
                        print(f"[*] Connection closed")
                        break
                    print(f"[*] Got config packet: 0x{pkt_id:02x} ({len(pkt_data)} bytes)")
                    
                    # 0x07 = SelectKnownPacks (serverbound response needed)
                    if pkt_id == 0x07:
                        print(f"[+] Got SelectKnownPacks request")
                        # Send SelectKnownPacks response (serverbound 0x07)
                        # Format: varint count, then for each: namespace, id, version
                        # Empty selection = varint(0)
                        response = write_varint(0)  # 0 known packs
                        send_packet(sock, 0x07, response)
                        print(f"[+] Sent SelectKnownPacks response (empty)")
                    
                    if pkt_id == 0x0b:  # FinishConfiguration (clientbound)
                        print(f"[+] Server sent Finish Configuration")
                        # Send FinishConfiguration ACK back (serverbound 0x03)
                        send_packet(sock, 0x03, b'')
                        print(f"[+] Sent FinishConfiguration ACK")
                        
                        # Now we should be in Play state
                        # Wait for Login packet (Play state)
                        time.sleep(0.5)
                        pkt_id, pkt_data = recv_packet(sock)
                        if pkt_id is not None:
                            print(f"[+] Got Play packet: 0x{pkt_id:02x} ({len(pkt_data)} bytes)")
                        break
                except socket.timeout:
                    print(f"[*] No more packets (timeout)")
                    break
            
            sock.close()
            return True
        elif packet_id == 0x00:  # Disconnect in Login
            msg = json.loads(payload[2:].decode())  # Skip varint length
            print(f"[-] Disconnect: {msg}")
            sock.close()
            return False
        else:
            print(f"[-] Unexpected packet: 0x{packet_id:02x}")
            sock.close()
            return False
            
    except Exception as e:
        print(f"[-] Error: {e}")
        sock.close()
        return False

if __name__ == "__main__":
    host = sys.argv[1] if len(sys.argv) > 1 else "localhost"
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 25565
    
    print(f"Testing full login flow to {host}:{port}...")
    success = login_flow(host, port)
    sys.exit(0 if success else 1)
