def collatz_steps(n: int) -> int:
    steps = 0
    while n > 1:
        if (n & 1) == 0:
            n >>= 1
        else:
            n = n * 3 + 1
        steps += 1
    return steps

def main() -> None:
    total = 0
    for i in range(1, 200_001):
        total += collatz_steps(i)
    print(total)

if __name__ == "__main__":
    main()
