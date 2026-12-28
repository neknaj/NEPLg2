def fannkuch(n):
    """順列、回転数、反転用の領域を一つのリストに格納する。"""
    if type(n) is not int or n < 1 or n > 10:
        return -1
    try:
        cells = [0] * (3 * n)
    except MemoryError:
        return -1
    rotations = n
    work = 2 * n
    index = 0
    while index < n:
        cells[index] = index
        index += 1

    checksum = 0
    maximum = 0
    sign = 1
    level = 0
    while level < n:
        # 先頭が 0 のときはコピーを省く。元の順列を残し、作業領域だけを反転する。
        first = cells[0]
        flips = 0
        if first != 0:
            copy = 0
            while copy < n:
                cells[work + copy] = cells[copy]
                copy += 1
            while first != 0:
                left = 0
                right = first
                while left < right:
                    value = cells[work + left]
                    cells[work + left] = cells[work + right]
                    cells[work + right] = value
                    left += 1
                    right -= 1
                first = cells[work]
                flips += 1
        checksum += sign * flips
        sign = -sign
        if flips > maximum:
            maximum = flips

        # 添字 0 から level までを左に 1 要素回転する。一周したら区間を広げる。
        level = 1
        carry = True
        while carry and level < n:
            head = cells[0]
            i = 0
            while i < level:
                cells[i] = cells[i + 1]
                i += 1
            cells[level] = head
            count = cells[rotations + level]
            if count < level:
                cells[rotations + level] = count + 1
                carry = False
            else:
                cells[rotations + level] = 0
                level += 1
    return checksum * 128 + maximum
