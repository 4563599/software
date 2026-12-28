package com.demo.collections;

import java.lang.reflect.Field;
import java.util.ArrayList;

/**
 * J15 ArrayList 的扩容
 * 场景：一次加载 100 万条记录。
 * 看什么：直接看到内部数组什么时候变大、变成多大；提前说好大小能省多少次搬家。
 */
public class J15_ArrayListGrow {

    /** 偷看 ArrayList 里面真正的数组有多长 */
    static int capacity(ArrayList<?> list) throws Exception {
        Field field = ArrayList.class.getDeclaredField("elementData");
        field.setAccessible(true);
        return ((Object[]) field.get(list)).length;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 一个个加，看里面的数组什么时候变大 ==");
        ArrayList<Integer> list = new ArrayList<>();
        int last = capacity(list);
        System.out.println("  刚创建：" + last + "（还没放东西，先不占地方）");
        for (int i = 1; i <= 120; i++) {
            // ① 每加一个，就看一眼里面的数组有多长
            list.add(i);
            int now = capacity(list);
            // 关键：新长度 = 旧长度 + 旧长度 / 2
            if (now != last) {
                System.out.printf("  加第 %3d 个时：%3d → %3d  %s%n", i, last, now, "█".repeat(now / 4));
                last = now;
            }
        }

        System.out.println("\n== 放 100 万个，一共搬家几次 ==");
        for (int first : new int[]{0, 1_000_000}) {
            // ② 关键：第一次不说大小，第二次提前说好要 100 万
            ArrayList<Integer> big = first == 0 ? new ArrayList<>() : new ArrayList<>(first);
            int moves = 0;
            long copied = 0;
            int size = capacity(big);
            for (int i = 0; i < 1_000_000; i++) {
                big.add(i);
                // 隔一会儿看一次，不影响结果
                if ((i & 1023) == 0 || i < 5000) {
                    int now = capacity(big);
                    if (now != size) { moves++; copied += size; size = now; }
                }
            }
            System.out.printf("  %-24s 搬家 %2d 次，一共抄了 %,9d 个元素%n",
                    first == 0 ? "new ArrayList<>()" : "new ArrayList<>(1000000)", moves, copied);
        }

        System.out.println("\n== 删掉之后不会自动变小 ==");
        // ③ 清空以后，再看数组有多长
        list.clear();
        System.out.println("  clear() 之后数组长度还是 " + capacity(list));
        // ④ 要手动调这个方法，数组才会变小
        list.trimToSize();
        System.out.println("  trimToSize() 之后是 " + capacity(list));
    }
}
