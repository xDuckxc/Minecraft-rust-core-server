#!/usr/bin/env python3
"""
Simple Minecraft server connection test.
Connects to server and prints protocol exchange.
"""

import socket
import struct
import sys

def read_varint(sock):
    """Read a variable-length integer from socket."""
    result = 0
    for i in range(5):
        byte = sock.recv(1)
        if not byte:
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

def handshake(host, port):
    """Send handshake packet."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.connect((host, port))
    print(f"[*] Connected to {host}:{port}")
    
    # Handshake packet: protocol version 769 (1.21.4)
    protocol = 769
    state = 2  # 1=status, 2=login
    
    handshake = bytearray()
    handshake.extend(write_varint(protocol))
    handshake.extend(write_varint(len(host)))
    handshake.extend(host.encode())
    handshake.extend(struct.pack('>H', port))
    handshake.extend(write_varint(state))
    
    # Packet format: [packet_length][packet_id][data]
    packet = write_varint(len(handshake) + 1)  # +1 for packet id
    packet += b'\x00'  # Handshake packet id
    packet += handshake
    
    sock.send(packet)
    print(f"[+] Sent Handshake")
    
    # Login Start packet - format: username, UUID
    username = "TestBot"
    login_packet = bytearray()
    login_packet.extend(write_varint(len(username)))
    login_packet.extend(username.encode())
    
    # UUID (16 bytes)
    import uuid
    test_uuid = uuid.UUID("00000000-0000-0000-0000-000000000000").bytes
    login_packet.extend(test_uuid)
    
    # NO properties or signature data - just username + UUID
    
    packet = write_varint(len(login_packet) + 1) + b'\x00' + login_packet
    sock.send(packet)
    print(f"[+] Sent Login Start: {username}")
    
    # Read response
    try:
        length = read_varint(sock)
        if length is None:
            print("[-] Connection closed")
            return False
        print(f"[*] Received packet length: {length}")
        
        packet_id = read_varint(sock)
        print(f"[*] Packet ID: 0x{packet_id:02x}")
        
        # Read rest of packet
        remaining = length - 1
        data = sock.recv(remaining)
        print(f"[*] Data ({len(data)} bytes): {data[:100].hex()}...")
        
        sock.close()
        print("[+] Success - server responded")
        return True
    except Exception as e:
        print(f"[-] Error reading response: {e}")
        sock.close()
        return False

if __name__ == "__main__":
    host = sys.argv[1] if len(sys.argv) > 1 else "localhost"
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 25565
    
    print(f"Testing connection to {host}:{port}...")
    success = handshake(host, port)
    sys.exit(0 if success else 1)
