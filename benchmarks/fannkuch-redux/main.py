def fannkuch(n):
    order = list(range(n))
    rotations = [0] * n
    checksum = 0
    maximum = 0
    sign = 1
    level = 0
    while level < n:
        # 元の順列を保ち、先頭の値に 1 を加えた個数だけ反転する。
        first = order[0]
        flips = 0
        if first != 0:
            work = order.copy()
            while first != 0:
                work[:first + 1] = work[first::-1]
                first = work[0]
                flips += 1
        checksum += sign * flips
        sign = -sign
        if flips > maximum:
            maximum = flips

        # 先頭の要素を添字 level に移すと、それまでの区間が左に一つ回転する。
        level = 1
        while level < n:
            order.insert(level, order.pop(0))
            if rotations[level] < level:
                rotations[level] += 1
                break
            rotations[level] = 0
            level += 1
    return checksum * 128 + maximum


print(fannkuch(7))
