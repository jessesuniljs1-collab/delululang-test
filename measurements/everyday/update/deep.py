n = 0
for i in range(10000):
    with open("data/a/b/c/d/e/in.txt") as f:
        n += len(f.read())
print(n)
