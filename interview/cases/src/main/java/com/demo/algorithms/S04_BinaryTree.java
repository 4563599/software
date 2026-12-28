package com.demo.algorithms;

import java.util.*;

/**
 * S04 二叉树、红黑树为什么存在
 * 场景：按编号快速查找订单。
 * 看什么：画出一棵树和四种遍历顺序；按顺序插入时，普通的树会歪成一条线，红黑树不会。
 */
public class S04_BinaryTree {
    static class Node { final int value; Node left, right; Node(int value) { this.value = value; } }

    static class Tree {
        Node root; int size;

        // 小的放左边，大的放右边
        void add(int value) {
            if (root == null) { root = new Node(value); return; }
            for (Node now = root; ; ) {
                if (value == now.value) return;
                Node next = value < now.value ? now.left : now.right;
                if (next == null) { if (value < now.value) now.left = new Node(value); else now.right = new Node(value); return; }
                now = next;
            }
        }

        // 找一个数要看几个节点
        int steps(int value) {
            int steps = 1;
            for (Node now = root; now != null && now.value != value; now = value < now.value ? now.left : now.right) steps++;
            return steps;
        }
    }

    static void pre(Node n, List<Integer> out) { if (n == null) return; out.add(n.value); pre(n.left, out); pre(n.right, out); }
    static void in(Node n, List<Integer> out) { if (n == null) return; in(n.left, out); out.add(n.value); in(n.right, out); }
    static void post(Node n, List<Integer> out) { if (n == null) return; post(n.left, out); post(n.right, out); out.add(n.value); }

    static List<Integer> level(Node root) {
        List<Integer> out = new ArrayList<>();
        // 关键：一层层来，要用队列
        Queue<Node> queue = new ArrayDeque<>(List.of(root));
        while (!queue.isEmpty()) {
            Node now = queue.poll();
            out.add(now.value);
            if (now.left != null) queue.add(now.left);
            if (now.right != null) queue.add(now.right);
        }
        return out;
    }

    // 横着画：右边在上，左边在下
    static void draw(Node node, String space) {
        if (node == null) return;
        draw(node.right, space + "      ");
        System.out.println(space + node.value);
        draw(node.left, space + "      ");
    }

    interface Walk { void run(Node node, List<Integer> out); }
    static List<Integer> list(Node root, Walk walk) { List<Integer> out = new ArrayList<>(); walk.run(root, out); return out; }

    public static void main(String[] args) throws Exception {
        Tree tree = new Tree();
        // ① 依次放进去，小的在左，大的在右
        for (int value : new int[]{50, 30, 70, 20, 40, 60, 80}) tree.add(value);
        System.out.println("== 依次放入 50 30 70 20 40 60 80（横着看，最左边是根） ==");
        draw(tree.root, "    ");
        // ② 三种遍历，只差 out.add 写在哪里
        System.out.println("  先序（根左右） " + list(tree.root, S04_BinaryTree::pre));
        System.out.println("  中序（左根右） " + list(tree.root, S04_BinaryTree::in) + "  ← 正好从小到大");
        System.out.println("  后序（左右根） " + list(tree.root, S04_BinaryTree::post));
        // ③ 一层一层看，用队列
        System.out.println("  层序（一层层） " + level(tree.root));

        System.out.println("\n== 按顺序放入 1 2 3 4 5，普通的树歪了 ==");
        Tree bad = new Tree();
        // ④ 按顺序放，每个都比前面大，只能一直往右
        for (int i = 1; i <= 5; i++) bad.add(i);
        draw(bad.root, "    ");

        System.out.println("\n== 按顺序放入 1 到 10000，找 10000 要看几个 ==");
        Tree line = new Tree();
        for (int i = 1; i <= 10_000; i++) line.add(i);
        // ⑤ 在歪掉的树里找最后一个
        System.out.println("  普通的树  " + line.steps(10_000) + " 个，和一个个找没有区别");
        int[] asked = {0};
        // TreeMap 就是红黑树
        TreeMap<Integer, Integer> red = new TreeMap<>((x, y) -> { asked[0]++; return Integer.compare(x, y); });
        for (int i = 1; i <= 10_000; i++) red.put(i, i);
        asked[0] = 0;
        // ⑥ 在红黑树里找同一个
        red.get(10_000);
        System.out.println("  红黑树    " + asked[0] + " 个，因为它一歪就自己转正");
        System.out.println("  （最理想的情况是 " + (int) Math.ceil(Math.log(10_000) / Math.log(2)) + " 个）");
    }
}
