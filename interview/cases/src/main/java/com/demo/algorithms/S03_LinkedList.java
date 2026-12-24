package com.demo.algorithms;

/**
 * S03 单链表：增删、反转、找环、找相交
 * 场景：播放列表，每首歌只知道下一首是谁。
 * 看什么：反转时箭头怎么一个个掉头；快慢两个指针怎么在环里相遇；两条链表在哪里汇合。
 */
public class S03_LinkedList {
    static class Node {
        final int value; Node next;
        Node(int value) { this.value = value; }
    }

    static Node of(int... values) {
        Node head = null;
        for (int i = values.length - 1; i >= 0; i--) { Node node = new Node(values[i]); node.next = head; head = node; }
        return head;
    }

    static String text(Node node) {
        StringBuilder out = new StringBuilder();
        for (; node != null; node = node.next) out.append(node.value).append(" → ");
        return out.append("空").toString();
    }

    /** 插到第 index 个位置 */
    static Node insert(Node head, int index, int value) {
        Node before = new Node(0), node = new Node(value);
        before.next = head;                                 // 前面垫一个假的头，插到最前面时就不用特殊处理
        Node now = before;
        for (int i = 0; i < index; i++) now = now.next;
        node.next = now.next;                               // 关键：先接上后面的，再改前面的；反过来后面就丢了
        now.next = node;
        return before.next;
    }

    static Node remove(Node head, int value) {
        Node before = new Node(0);
        before.next = head;
        for (Node now = before; now.next != null; now = now.next) if (now.next.value == value) { now.next = now.next.next; break; }  // 跳过它
        return before.next;
    }

    static Node reverse(Node head) {
        Node done = null, now = head;
        for (int step = 1; now != null; step++) {
            Node next = now.next;                           // 1. 先记住下一个，不然断开就找不到了
            now.next = done;                                // 2. 关键：箭头掉头
            done = now;                                     // 3. 往前走一步
            now = next;
            System.out.printf("  第 %d 步  已反转 %-24s 还剩 %s%n", step, text(done), text(now));
        }
        return done;
    }

    /** 有环就返回环的入口 */
    static Node entrance(Node head) {
        Node slow = head, fast = head;
        for (int step = 1; fast != null && fast.next != null; step++) {
            slow = slow.next;                               // 慢的走一步
            fast = fast.next.next;                          // 关键：快的走两步，有环就一定会追上
            System.out.println("  第 " + step + " 步  慢的在 " + slow.value + "，快的在 " + (fast == null ? "空" : fast.value));
            if (slow == fast) {
                System.out.println("  追上了，有环！再从头和相遇点各走一步一步，再次相遇的地方就是入口");
                for (slow = head; slow != fast; slow = slow.next) fast = fast.next;
                return slow;
            }
        }
        return null;
    }

    static Node meet(Node a, Node b) {
        Node p = a, q = b;
        while (p != q) {                                    // 关键：走完自己的，再走对方的，两边走的路一样长
            p = p == null ? b : p.next;
            q = q == null ? a : q.next;
        }
        return p;                                           // 不相交时，两个会同时走到空
    }

    public static void main(String[] args) {
        System.out.println("== 增和删 ==");
        Node list = of(1, 2, 4);
        System.out.println("  原来         " + text(list));
        System.out.println("  第 2 位插入 3 " + text(list = insert(list, 2, 3)));
        System.out.println("  删掉 1       " + text(remove(list, 1)));

        System.out.println("\n== 反转 1 2 3 4 ==");
        reverse(of(1, 2, 3, 4));

        System.out.println("\n== 有没有环：1 → 2 → 3 → 4 → 5 → 回到 3 ==");
        Node ring = of(1, 2, 3, 4, 5);
        Node three = ring.next.next;
        three.next.next.next = three;                       // 5 接回 3
        System.out.println("  入口是 " + entrance(ring).value);
        System.out.println("  没有环的链表：");
        System.out.println("  结果 " + (entrance(of(1, 2, 3)) == null ? "快的走到头了，没有环" : ""));

        System.out.println("\n== 两条链表在哪里汇合 ==");
        Node tail = of(8, 9), a = of(1, 2, 3), b = of(6);
        a.next.next.next = tail;
        b.next = tail;                                      // 接到同一个节点上，不是值一样就算
        System.out.println("  甲：" + text(a) + "\n  乙：" + text(b));
        System.out.println("  从 " + meet(a, b).value + " 开始是同一段；值一样但不相交的 → " + (meet(of(1, 8), of(2, 8)) == null ? "没有汇合" : "算错了"));
    }
}
