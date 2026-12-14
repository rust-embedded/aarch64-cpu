/*
Sample Adler-32 code from Arm
*/

const unsigned int MOD_ADLER = 65521;

unsigned int libadler_simple(unsigned char *data, unsigned int len) {
    unsigned int a = 1, b = 0;
    unsigned int index;
    
    // Process each byte of the data in order
    for (index = 0; index < len; ++index)
    {
        a = (a + data[index]) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    
    return (b << 16) | a;
}
