package com.hybridmc.shim.ipc;

import java.lang.invoke.MethodHandles;
import java.lang.invoke.VarHandle;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/**
 * Wait-free bounded SPSC ring buffer over a shared DirectByteBuffer.
 *
 * <p>Byte layout matches {@code crates/mc_jvm_bridge/src/ring.rs} exactly
 * (little-endian, 192-byte cache-line padded header).
 */
public final class RingBuffer {
    public static final int HEADER_BYTES = 192;
    private static final int RECORD_HEADER_BYTES = 8;
    private static final int FLAG_WRAP_SKIP = 0xFFFF;

    private static final int OFF_WRITE_POS = 0;
    private static final int OFF_CAPACITY = 8;
    private static final int OFF_DROPPED = 16;
    private static final int OFF_READ_POS = 64;

    private static final VarHandle LONG_VIEW =
            MethodHandles.byteBufferViewVarHandle(long[].class, ByteOrder.LITTLE_ENDIAN);

    private final ByteBuffer buffer;
    private final int capacity;
    private final long mask;

    public RingBuffer(ByteBuffer directBuffer) {
        if (directBuffer == null || !directBuffer.isDirect()) {
            throw new IllegalArgumentException("RingBuffer requires a non-null DirectByteBuffer");
        }
        this.buffer = directBuffer.duplicate().order(ByteOrder.LITTLE_ENDIAN);
        int cap = (int) (long) LONG_VIEW.getAcquire(this.buffer, OFF_CAPACITY);
        if (cap < 64 || (cap & (cap - 1)) != 0 || HEADER_BYTES + cap > this.buffer.capacity()) {
            throw new IllegalArgumentException("Invalid ring buffer capacity: " + cap);
        }
        this.capacity = cap;
        this.mask = (long) (cap - 1);
    }

    public int capacity() {
        return capacity;
    }

    public record Record(int typeId, byte[] payload) {}

    private static int align4(int n) {
        return (n + 3) & ~3;
    }

    public boolean tryPush(int typeId, byte[] payload) {
        int payloadLen = payload.length;
        int recordLen = align4(RECORD_HEADER_BYTES + payloadLen);
        if (recordLen > capacity) {
            incrementDropped();
            return false;
        }

        long wp = (long) LONG_VIEW.get(buffer, OFF_WRITE_POS);
        long rp = (long) LONG_VIEW.getAcquire(buffer, OFF_READ_POS);
        int used = (int) (wp - rp);
        if (used < 0 || used > capacity) {
            incrementDropped();
            return false;
        }
        int free = capacity - used;
        int offset = (int) (wp & mask);
        int tail = capacity - offset;

        if (tail < recordLen) {
            if (free < tail + recordLen) {
                incrementDropped();
                return false;
            }
            if (tail >= RECORD_HEADER_BYTES) {
                writeRecordHeader(offset, 0, FLAG_WRAP_SKIP, 0);
            }
            wp += tail;
            free -= tail;
            offset = 0;
        }

        if (free < recordLen) {
            incrementDropped();
            return false;
        }

        writeRecordHeader(offset, typeId, 0, payloadLen);
        int dst = HEADER_BYTES + offset + RECORD_HEADER_BYTES;
        buffer.position(dst);
        buffer.put(payload);
        int pad = recordLen - (RECORD_HEADER_BYTES + payloadLen);
        for (int i = 0; i < pad; i++) {
            buffer.put((byte) 0);
        }
        LONG_VIEW.setRelease(buffer, OFF_WRITE_POS, wp + recordLen);
        return true;
    }

    public Record tryPop() {
        long rp = (long) LONG_VIEW.get(buffer, OFF_READ_POS);
        long wp = (long) LONG_VIEW.getAcquire(buffer, OFF_WRITE_POS);

        while (true) {
            long availLong = wp - rp;
            if (availLong <= 0) {
                return null;
            }
            int available = (int) Math.min(availLong, capacity);
            int offset = (int) (rp & mask);
            int tail = capacity - offset;
            if (tail < RECORD_HEADER_BYTES) {
                rp += tail;
                LONG_VIEW.setRelease(buffer, OFF_READ_POS, rp);
                continue;
            }
            int pos = HEADER_BYTES + offset;
            int typeId = Short.toUnsignedInt(buffer.getShort(pos));
            int flags = Short.toUnsignedInt(buffer.getShort(pos + 2));
            int payloadLen = buffer.getInt(pos + 4);
            if (flags == FLAG_WRAP_SKIP) {
                rp += tail;
                LONG_VIEW.setRelease(buffer, OFF_READ_POS, rp);
                continue;
            }
            if (payloadLen < 0) {
                LONG_VIEW.setRelease(buffer, OFF_READ_POS, wp);
                return null;
            }
            int recordLen = align4(RECORD_HEADER_BYTES + payloadLen);
            if (recordLen > available || recordLen > tail) {
                LONG_VIEW.setRelease(buffer, OFF_READ_POS, wp);
                return null;
            }
            byte[] payload = new byte[payloadLen];
            buffer.position(pos + RECORD_HEADER_BYTES);
            buffer.get(payload);
            LONG_VIEW.setRelease(buffer, OFF_READ_POS, rp + recordLen);
            return new Record(typeId, payload);
        }
    }

    private void writeRecordHeader(int offset, int typeId, int flags, int payloadLen) {
        int pos = HEADER_BYTES + offset;
        buffer.putShort(pos, (short) typeId);
        buffer.putShort(pos + 2, (short) flags);
        buffer.putInt(pos + 4, payloadLen);
    }

    private void incrementDropped() {
        long dropped = (long) LONG_VIEW.get(buffer, OFF_DROPPED);
        LONG_VIEW.setRelease(buffer, OFF_DROPPED, dropped + 1L);
    }
}
